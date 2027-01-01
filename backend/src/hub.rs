//! Live state: connections, rooms and running games.
//!
//! Everything sits behind one mutex that is only held for short synchronous
//! sections. Database writes are handed to a background task as `Job`s.

use crate::game::Event;
use crate::rules::{card_name, Card};
use crate::table::{Action, Kind, Table};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const CHAT_HISTORY: usize = 50;
const MAX_ROOMS: usize = 500;
/// How long an idle seat or an empty room survives without a connection.
const GRACE: Duration = Duration::from_secs(45);

/// Time to read the result before the next game deals itself.
const NEXT_DEAL: Duration = Duration::from_secs(10);

pub type ConnId = u64;

#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub avatar: Option<String>,
    pub points: i64,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Create {
        name: String,
        private: bool,
        bet: i64,
        turn_secs: u64,
        #[serde(default)]
        kneel: bool,
        #[serde(default)]
        game: Kind,
    },
    Join { code: String, #[serde(default)] sit: bool },
    Leave,
    Sit { seat: usize },
    Stand,
    /// Cancel auto-play after being away.
    Back,
    /// Host: play something else from the next deal on.
    SetGame { game: Kind },
    /// Host: deal now. Later games follow on their own until the host pauses.
    Start,
    Pause,
    Play { cards: Vec<Card> },
    Pass,
    /// Phom: take a card from the stock, or the previous discard.
    Draw,
    Eat,
    /// Sam: declare, or decline to.
    Declare { yes: bool },
    Chat { text: String },
    Kick { user_id: i64 },
    Invite { user_id: i64 },
    /// Direct message; handled by the websocket task because it needs the database.
    Dm { to: i64, text: String },
}

pub struct GameRecord {
    pub kind: &'static str,
    pub room_code: String,
    pub room_name: String,
    pub bet: i64,
    pub instant: Option<&'static str>,
    /// (user_id, place, cong, delta)
    pub players: Vec<(i64, i32, bool, i64)>,
}

struct Conn {
    user: User,
    tx: mpsc::Sender<String>,
    room: Option<String>,
}

struct Seat {
    user: User,
    /// Left the table mid-game; the seat is freed when the game ends.
    left: bool,
    /// Consecutive timeouts.
    missed: u32,
    offline_since: Option<Instant>,
}

impl Seat {
    fn new(user: User) -> Self {
        Seat { user, left: false, missed: 0, offline_since: None }
    }
    fn auto(&self) -> bool {
        self.left || self.missed >= 2
    }
}

struct Room {
    name: String,
    private: bool,
    bet: i64,
    turn_secs: u64,
    host: i64,
    seats: Vec<Option<Seat>>,
    kind: Kind,
    game: Option<Table>,
    deadline: Instant,
    last_winner: Option<i64>,
    /// Who is on their knees and for how long; `None` when the table plays without kneeling.
    /// Kept per person, so leaving the seat is no way out.
    kneeling: Option<HashMap<i64, Knees>>,
    chat: VecDeque<Value>,
    result: Option<Value>,
    /// Keep dealing after each game; set by the first deal.
    auto_deal: bool,
    next_deal: Option<Instant>,
    empty_since: Option<Instant>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Knees {
    down: bool,
    /// Games lost or still spent kneeling at this table.
    games: u32,
}

/// Last place kneels, and stays down until finishing first.
/// Returns who went down and who may sit again.
fn update_kneeling(kneeling: &mut HashMap<i64, Knees>, results: &[(i64, i32, bool, i64)]) -> (Vec<i64>, Vec<i64>) {
    let (mut down, mut up) = (vec![], vec![]);
    for &(user, place, cong, _) in results {
        let k = kneeling.entry(user).or_default();
        let was_down = k.down;
        if place == 1 {
            k.down = false;
        } else if cong || place as usize == results.len() {
            k.down = true;
        }
        k.games += k.down as u32;
        match (was_down, k.down) {
            (false, true) => down.push(user),
            (true, false) => up.push(user),
            _ => {}
        }
    }
    (down, up)
}

impl Room {
    fn seat_of(&self, user_id: i64) -> Option<usize> {
        self.seats.iter().position(|s| s.as_ref().is_some_and(|s| s.user.id == user_id))
    }

    fn player_of(&self, user_id: i64) -> Option<usize> {
        self.game.as_ref()?.players().iter().position(|p| p.user_id == user_id)
    }

    fn reset_deadline(&mut self) {
        let Some(g) = &self.game else { return };
        let seat = self.seats[g.turn().seat].as_ref();
        let secs = match seat {
            _ if g.declaring() => 10,
            Some(s) if s.left => 1,
            Some(s) if s.auto() => 3,
            _ => self.turn_secs,
        };
        self.deadline = Instant::now() + Duration::from_secs(secs);
    }

    /// Starts or cancels the countdown to the next game, depending on who is there.
    fn schedule(&mut self) {
        let ready = self.seats.iter().flatten().filter(|s| s.offline_since.is_none()).count();
        if self.auto_deal && self.game.is_none() && ready >= 2 {
            self.next_deal.get_or_insert_with(|| Instant::now() + NEXT_DEAL);
        } else {
            self.next_deal = None;
        }
    }

    fn fix_host(&mut self) {
        if self.seat_of(self.host).is_none() {
            let next = self.seats.iter().flatten().filter(|s| !s.left).min_by_key(|s| s.offline_since.is_some());
            if let Some(s) = next {
                self.host = s.user.id;
            }
        }
    }

    /// Frees the seat, or hands it to auto-play while a game is running.
    fn stand(&mut self, user_id: i64) {
        let Some(i) = self.seat_of(user_id) else { return };
        if self.player_of(user_id).is_some() {
            self.seats[i].as_mut().unwrap().left = true;
            let g = self.game.as_ref().unwrap();
            if g.turn().user_id == user_id {
                self.reset_deadline();
            }
        } else {
            self.seats[i] = None;
        }
        self.fix_host();
    }

    fn view(&self, code: &str, viewer: i64, spectators: &[Value]) -> Value {
        let seats: Vec<Value> = self
            .seats
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let Some(s) = s else { return Value::Null };
                let knees = self.kneeling.as_ref().and_then(|k| k.get(&s.user.id)).copied().unwrap_or_default();
                let p = self.game.as_ref().and_then(|g| g.players().iter().find(|p| p.seat == i));
                json!({
                    "user": s.user,
                    "online": s.offline_since.is_none(),
                    "auto": s.auto(),
                    "in_game": p.is_some(),
                    "cards": p.map_or(0, |p| p.hand.len()),
                    "passed": p.is_some_and(|p| p.passed),
                    "cong": p.is_some_and(|p| p.cong),
                    "place": p.and_then(|p| p.place),
                    "kneeling": knees.down,
                    "knelt": knees.games,
                })
            })
            .collect();
        let me = self.player_of(viewer);
        let game = self.game.as_ref().map(|g| {
            let mut v = g.view(me);
            v["turn_left_ms"] = json!(self.deadline.saturating_duration_since(Instant::now()).as_millis() as u64);
            v
        });
        json!({
            "type": "room",
            "code": code,
            "name": self.name,
            "private": self.private,
            "bet": self.bet,
            "turn_secs": self.turn_secs,
            "kneel": self.kneeling.is_some(),
            "kind": self.kind,
            "host": self.host,
            "seats": seats,
            "you_seat": self.seat_of(viewer),
            // Only ever the viewer's own cards. Spectators get an empty hand.
            "hand": me.map_or(&[][..], |i| &self.game.as_ref().unwrap().players()[i].hand),
            "game": game,
            "result": self.result,
            "next_deal_ms": self.next_deal.map(|t| t.saturating_duration_since(Instant::now()).as_millis() as u64),
            "spectators": spectators,
        })
    }
}

pub struct Hub {
    conns: HashMap<ConnId, Conn>,
    rooms: BTreeMap<String, Room>,
    next_conn: ConnId,
    lobby_dirty: bool,
    jobs: mpsc::UnboundedSender<GameRecord>,
    /// Identifies the web build, so pages left open across an update reload themselves.
    web_version: String,
}

type Res = Result<(), &'static str>;

impl Hub {
    pub fn new(jobs: mpsc::UnboundedSender<GameRecord>, web_version: String) -> Self {
        Hub { conns: HashMap::new(), rooms: BTreeMap::new(), next_conn: 1, lobby_dirty: false, jobs, web_version }
    }

    // ---- connections ----

    pub fn connect(&mut self, user: User, tx: mpsc::Sender<String>) -> ConnId {
        let id = self.next_conn;
        self.next_conn += 1;
        let _ = tx.try_send(json!({"type": "hello", "me": user, "version": self.web_version}).to_string());
        let _ = tx.try_send(self.lobby_msg());
        self.conns.insert(id, Conn { user, tx, room: None });
        self.lobby_dirty = true;
        id
    }

    pub fn disconnect(&mut self, conn: ConnId) {
        let Some(c) = self.conns.remove(&conn) else { return };
        self.lobby_dirty = true;
        if let Some(code) = c.room {
            self.after_exit(&code, c.user.id);
        }
    }

    /// A connection stopped watching a room: update presence there.
    fn after_exit(&mut self, code: &str, user_id: i64) {
        let still_here = self.present(code, user_id);
        if let Some(room) = self.rooms.get_mut(code) {
            if let (false, Some(i)) = (still_here, room.seat_of(user_id)) {
                room.seats[i].as_mut().unwrap().offline_since = Some(Instant::now());
            }
        }
        self.broadcast_room(code);
    }

    fn present(&self, code: &str, user_id: i64) -> bool {
        self.conns.values().any(|c| c.user.id == user_id && c.room.as_deref() == Some(code))
    }

    fn send(&self, conn: ConnId, msg: &Value) {
        if let Some(c) = self.conns.get(&conn) {
            // A full queue means a stalled client; its next snapshot catches it up.
            let _ = c.tx.try_send(msg.to_string());
        }
    }

    pub fn send_user(&self, user_id: i64, msg: &Value) -> bool {
        let text = msg.to_string();
        let mut sent = false;
        for c in self.conns.values().filter(|c| c.user.id == user_id) {
            sent |= c.tx.try_send(text.clone()).is_ok();
        }
        sent
    }

    pub fn name_in_use(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        let seated = self.rooms.values().flat_map(|r| r.seats.iter().flatten()).map(|s| &s.user);
        self.conns.values().map(|c| &c.user).chain(seated).any(|u| u.name.to_lowercase() == name)
    }

    pub fn rename(&mut self, user_id: i64, name: &str) {
        let mut codes = HashSet::new();
        for c in self.conns.values_mut().filter(|c| c.user.id == user_id) {
            c.user.name = name.to_owned();
            codes.extend(c.room.clone());
        }
        for (code, room) in &mut self.rooms {
            for s in room.seats.iter_mut().flatten().filter(|s| s.user.id == user_id) {
                s.user.name = name.to_owned();
                codes.insert(code.clone());
            }
        }
        for code in codes {
            self.broadcast_room(&code);
        }
        self.lobby_dirty = true;
    }

    // ---- outgoing snapshots ----

    fn lobby_msg(&self) -> String {
        let rooms: Vec<Value> = self
            .rooms
            .iter()
            .filter(|(_, r)| !r.private)
            .map(|(code, r)| {
                json!({
                    "code": code,
                    "name": r.name,
                    "bet": r.bet,
                    "turn_secs": r.turn_secs,
                    "kneel": r.kneeling.is_some(),
                    "kind": r.kind,
                    "playing": r.game.is_some(),
                    "seats": r.seats.len(),
                    "players": r.seats.iter().flatten().map(|s| &s.user).collect::<Vec<_>>(),
                    "spectators": self.spectators(code).len(),
                })
            })
            .collect();
        let online: BTreeMap<i64, &User> = self.conns.values().map(|c| (c.user.id, &c.user)).collect();
        json!({"type": "lobby", "rooms": rooms, "online": online.values().collect::<Vec<_>>()}).to_string()
    }

    fn spectators(&self, code: &str) -> Vec<Value> {
        let Some(room) = self.rooms.get(code) else { return vec![] };
        let users: BTreeMap<i64, &User> = self
            .conns
            .values()
            .filter(|c| c.room.as_deref() == Some(code) && room.seat_of(c.user.id).is_none())
            .map(|c| (c.user.id, &c.user))
            .collect();
        users.values().map(|u| json!(u)).collect()
    }

    fn broadcast_room(&mut self, code: &str) {
        if let Some(room) = self.rooms.get_mut(code) {
            room.schedule();
        }
        self.lobby_dirty = true;
        let Some(room) = self.rooms.get(code) else { return };
        let spectators = self.spectators(code);
        for (id, c) in self.conns.iter().filter(|(_, c)| c.room.as_deref() == Some(code)) {
            self.send(*id, &room.view(code, c.user.id, &spectators));
        }
    }

    fn post(&mut self, code: &str, from: Option<&User>, text: &str, important: bool) {
        let Some(room) = self.rooms.get_mut(code) else { return };
        let msg = json!({
            "type": "chat",
            "from": from,
            "spectator": from.is_some_and(|u| room.seat_of(u.id).is_none()),
            "text": text,
            "important": important,
            "at": chrono::Utc::now(),
        });
        room.chat.push_back(msg.clone());
        if room.chat.len() > CHAT_HISTORY {
            room.chat.pop_front();
        }
        for (id, _) in self.conns.iter().filter(|(_, c)| c.room.as_deref() == Some(code)) {
            self.send(*id, &msg);
        }
    }

    // ---- commands ----

    pub fn handle(&mut self, conn: ConnId, msg: ClientMsg) {
        if let Err(text) = self.dispatch(conn, msg) {
            self.send(conn, &json!({"type": "error", "text": text}));
        }
    }

    fn dispatch(&mut self, conn: ConnId, msg: ClientMsg) -> Res {
        let c = self.conns.get(&conn).ok_or("Connection closed")?;
        let user = c.user.clone();
        let code = c.room.clone();
        match msg {
            msg @ ClientMsg::Create { .. } => return self.create(conn, user, msg),
            ClientMsg::Join { code, sit } => return self.join(conn, user, code.trim().to_uppercase(), sit),
            ClientMsg::Dm { .. } => return Ok(()),
            _ => {}
        }
        let code = code.ok_or("You are not in a room")?;
        let room = self.rooms.get_mut(&code).ok_or("This room has closed")?;
        match msg {
            ClientMsg::Leave => {
                room.stand(user.id);
                // Other tabs of the same person leave too, otherwise they would linger as viewers.
                for c in self.conns.values_mut() {
                    if c.user.id == user.id && c.room.as_deref() == Some(&code) {
                        c.room = None;
                        let _ = c.tx.try_send(json!({"type": "left"}).to_string());
                    }
                }
                self.post(&code, None, &format!("{} left the room", user.name), false);
            }
            ClientMsg::Sit { seat } => {
                self.sit(&code, &user, Some(seat))?;
            }
            ClientMsg::Stand => {
                room.seat_of(user.id).ok_or("You are not seated")?;
                room.stand(user.id);
            }
            ClientMsg::Back => {
                let i = room.seat_of(user.id).ok_or("You are not seated")?;
                let s = room.seats[i].as_mut().unwrap();
                let was_auto = s.auto();
                s.left = false;
                s.missed = 0;
                let my_turn = room.game.as_ref().is_some_and(|g| g.turn().user_id == user.id);
                if was_auto && my_turn {
                    room.reset_deadline();
                }
            }
            ClientMsg::Start => {
                if room.host != user.id {
                    return Err("Only the host can deal");
                }
                self.deal(&code)?;
                self.rooms.get_mut(&code).unwrap().auto_deal = true;
            }
            ClientMsg::Pause => {
                if room.host != user.id {
                    return Err("Only the host can pause");
                }
                room.auto_deal = false;
            }
            ClientMsg::SetGame { game } => {
                if room.host != user.id {
                    return Err("Only the host can change the game");
                }
                if room.game.is_some() {
                    return Err("Wait until this game is over");
                }
                if room.kind != game {
                    if room.seats.iter().flatten().count() > game.seats() {
                        return Err("Only four can play that game, so someone has to stand up first");
                    }
                    // Whoever sits beyond the last seat moves to a free one.
                    for i in game.seats()..room.seats.len() {
                        if let Some(s) = room.seats[i].take() {
                            *room.seats.iter_mut().find(|s| s.is_none()).unwrap() = Some(s);
                        }
                    }
                    room.seats.resize_with(game.seats(), || None);
                    room.kind = game;
                    room.last_winner = None;
                    room.result = None;
                    // A full countdown for the new choice.
                    room.next_deal = None;
                }
            }
            ClientMsg::Play { cards } => return self.act(&code, user.id, Action::Play(cards)),
            ClientMsg::Pass => return self.act(&code, user.id, Action::Pass),
            ClientMsg::Draw => return self.act(&code, user.id, Action::Draw),
            ClientMsg::Eat => return self.act(&code, user.id, Action::Eat),
            ClientMsg::Declare { yes } => return self.act(&code, user.id, Action::Declare(yes)),
            ClientMsg::Chat { text } => {
                let text: String = text.trim().chars().take(300).collect();
                if !text.is_empty() {
                    self.post(&code, Some(&user), &text, false);
                }
                return Ok(());
            }
            ClientMsg::Kick { user_id } => {
                if room.host != user.id {
                    return Err("Only the host can remove players");
                }
                if room.game.is_some() {
                    return Err("Wait until the game is over to remove a player");
                }
                let i = room.seat_of(user_id).filter(|_| user_id != user.id).ok_or("That player is not seated")?;
                let gone = room.seats[i].take().unwrap();
                self.post(&code, None, &format!("{} was moved to the viewers by the host", gone.user.name), false);
            }
            ClientMsg::Invite { user_id } => {
                let invite = json!({"type": "invite", "from": user, "code": code, "room": room.name});
                if !self.send_user(user_id, &invite) {
                    return Err("That player is offline");
                }
                return Ok(());
            }
            ClientMsg::Create { .. } | ClientMsg::Join { .. } | ClientMsg::Dm { .. } => unreachable!(),
        }
        self.broadcast_room(&code);
        Ok(())
    }

    fn act(&mut self, code: &str, user_id: i64, action: Action) -> Res {
        let room = self.rooms.get_mut(code).unwrap();
        let i = room.player_of(user_id).ok_or("You are not in this game")?;
        let game = room.game.as_mut().unwrap();
        // Answers to the Sam question share one clock.
        let shared_clock = game.declaring();
        let events = game.act(i, action)?;
        let deadline = (shared_clock && game.declaring()).then_some(room.deadline);
        self.moved(code, Some(user_id), events, deadline);
        Ok(())
    }

    fn create(&mut self, conn: ConnId, user: User, msg: ClientMsg) -> Res {
        let ClientMsg::Create { name, private, bet, turn_secs, kneel, game } = msg else { return Ok(()) };
        if !(1..=1000).contains(&bet) || !(10..=60).contains(&turn_secs) {
            return Err("Stake must be 1 to 1000 and turn time 10 to 60 seconds");
        }
        if self.rooms.len() >= MAX_ROOMS {
            return Err("The server has too many rooms right now");
        }
        self.check_free(user.id, "")?;
        let mut name: String = name.trim().chars().take(40).collect();
        if name.is_empty() {
            name = format!("{}'s table", user.name);
        }
        // No look-alike characters, codes are read out loud.
        const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
        let code = loop {
            let mut rng = rand::rng();
            let code: String = (0..6).map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char).collect();
            if !self.rooms.contains_key(&code) {
                break code;
            }
        };
        self.rooms.insert(
            code.clone(),
            Room {
                name,
                private,
                bet,
                turn_secs,
                host: user.id,
                seats: (0..game.seats()).map(|_| None).collect(),
                kind: game,
                game: None,
                deadline: Instant::now(),
                last_winner: None,
                kneeling: kneel.then(HashMap::new),
                chat: VecDeque::new(),
                result: None,
                auto_deal: false,
                next_deal: None,
                empty_since: None,
            },
        );
        self.join(conn, user, code, true)
    }

    fn join(&mut self, conn: ConnId, user: User, code: String, sit: bool) -> Res {
        if !self.rooms.contains_key(&code) {
            self.send(conn, &json!({"type": "left"}));
            return Err("This room does not exist or has closed");
        }
        let was_here = self.present(&code, user.id);
        let old = self.conns.get_mut(&conn).unwrap().room.replace(code.clone());
        if let Some(old) = old.filter(|o| *o != code) {
            self.after_exit(&old, user.id);
        }
        let room = self.rooms.get_mut(&code).unwrap();
        room.empty_since = None;
        let history = json!({"type": "chat_history", "messages": room.chat});
        let mine = room.seat_of(user.id);
        if let Some(i) = mine {
            let s = room.seats[i].as_mut().unwrap();
            s.offline_since = None;
            s.missed = 0;
            s.left &= !sit;
        }
        self.send(conn, &history);
        if !was_here && mine.is_none() {
            self.post(&code, None, &format!("{} joined the room", user.name), false);
        }
        let seated = if sit && mine.is_none() { self.sit(&code, &user, None) } else { Ok(()) };
        self.broadcast_room(&code);
        seated
    }

    /// One seat per person across all rooms.
    fn check_free(&self, user_id: i64, except: &str) -> Res {
        let busy = self.rooms.iter().any(|(c, r)| c != except && r.seat_of(user_id).is_some());
        if busy {
            return Err("You still have a seat in another room. Leave it first.");
        }
        Ok(())
    }

    fn sit(&mut self, code: &str, user: &User, seat: Option<usize>) -> Res {
        self.check_free(user.id, code)?;
        let room = self.rooms.get_mut(code).ok_or("This room has closed")?;
        if let Some(i) = room.seat_of(user.id) {
            if room.player_of(user.id).is_some() {
                room.seats[i].as_mut().unwrap().left = false;
                return Ok(());
            }
            room.seats[i] = None;
        }
        let i = match seat {
            Some(i) if i >= room.seats.len() => return Err("No such seat"),
            Some(i) => i,
            None => room.seats.iter().position(Option::is_none).ok_or("All seats are taken, you are watching")?,
        };
        if room.seats[i].is_some() {
            return Err("This seat is taken");
        }
        room.seats[i] = Some(Seat::new(user.clone()));
        room.fix_host();
        Ok(())
    }

    fn deal(&mut self, code: &str) -> Res {
        let room = self.rooms.get_mut(code).unwrap();
        if room.game.is_some() {
            return Err("The game has already started");
        }
        let seats: Vec<(i64, usize)> = room
            .seats
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().filter(|s| s.offline_since.is_none()).map(|s| (s.user.id, i)))
            .collect();
        if seats.len() < 2 {
            return Err("At least two players are needed");
        }
        room.next_deal = None;
        let (game, events) = Table::deal(room.kind, &seats, room.last_winner, room.bet);
        room.result = None;
        room.game = Some(game);
        self.post(code, None, "Cards dealt", false);
        self.moved(code, None, events, None);
        Ok(())
    }

    /// Everything that follows a change in the running game.
    fn moved(&mut self, code: &str, by: Option<i64>, events: Vec<Event>, deadline: Option<Instant>) {
        let room = self.rooms.get_mut(code).unwrap();
        if let Some(i) = by.and_then(|u| room.seat_of(u)) {
            let s = room.seats[i].as_mut().unwrap();
            s.missed = 0;
            s.left = false;
        }
        room.reset_deadline();
        if let Some(d) = deadline {
            room.deadline = d;
        }
        let g = room.game.as_ref().unwrap();
        let name = |i: usize| {
            room.seats[g.players()[i].seat].as_ref().map_or("A player", |s| s.user.name.as_str()).to_owned()
        };
        let texts: Vec<String> = events
            .iter()
            .map(|e| match *e {
                Event::Chop { by, from } => format!("{} chopped {}!", name(by), name(from)),
                Event::Out { player, place } => {
                    format!("{} finished {}", name(player), ["first", "second", "third"][place as usize - 1])
                }
                Event::Cong { player } => format!("{} is burned: no card played", name(player)),
                Event::Instant { player, reason } => format!("{} wins instantly with {reason}!", name(player)),
                Event::Declared { player } => format!("{} declares Sâm!", name(player)),
                Event::DeclarerBeaten { by, player } => format!("{} stopped {}'s Sâm!", name(by), name(player)),
                Event::DeclarerWon { player } => format!("{} made Sâm and sweeps the table!", name(player)),
                Event::Ate { by, from, card, stakes } => {
                    format!("{} ate {} from {} (+{stakes}×)", name(by), card_name(card), name(from))
                }
                Event::LaidDown { player, points: Some(n) } => format!("{} laid down with {n} points", name(player)),
                Event::LaidDown { player, points: None } => format!("{} has no meld and is burned", name(player)),
                Event::Feeder { player } => format!("{} fed the winner three cards and pays for everyone", name(player)),
            })
            .collect();
        let over = g.over();
        for (t, e) in texts.iter().zip(&events) {
            // Laying down happens to everyone in every game of Phỏm: chat only.
            self.post(code, None, t, !matches!(e, Event::LaidDown { points: Some(_), .. }));
        }
        if over {
            self.finish(code);
        }
        self.broadcast_room(code);
    }

    fn finish(&mut self, code: &str) {
        let room = self.rooms.get_mut(code).unwrap();
        let g = room.game.take().unwrap();
        let mut rows: Vec<Value> = vec![];
        for (i, p) in g.players().iter().enumerate() {
            let s = room.seats[p.seat].as_mut().unwrap();
            s.user.points += p.delta;
            rows.push(json!({
                "user": s.user, "place": p.place, "cong": p.cong, "delta": p.delta, "hand": p.hand, "note": g.note(i),
            }));
            for c in self.conns.values_mut().filter(|c| c.user.id == p.user_id) {
                c.user.points = s.user.points;
            }
        }
        rows.sort_by_key(|r| (r["place"].as_i64(), r["cong"].as_bool()));
        room.result = Some(json!({"rows": &rows, "instant": g.instant()}));
        room.last_winner = g.players().iter().find(|p| p.place == Some(1)).map(|p| p.user_id);
        // Games follow each other on their own, so nobody may keep losing points while away.
        let mut news = vec![];
        for s in &mut room.seats {
            if let Some(gone) = s.take_if(|s| s.auto()).filter(|s| !s.left) {
                news.push((format!("{} was away and gave up the seat", gone.user.name), false));
            }
        }
        room.fix_host();
        let players: Vec<_> = g.players().iter().map(|p| (p.user_id, p.place.unwrap_or(0), p.cong, p.delta)).collect();
        if let Some(kneeling) = &mut room.kneeling {
            let (down, up) = update_kneeling(kneeling, &players);
            let name = |id: &i64| rows.iter().find(|r| r["user"]["id"] == *id).and_then(|r| r["user"]["name"].as_str());
            news.extend(down.iter().filter_map(name).map(|n| (format!("{n} has to kneel"), true)));
            news.extend(up.iter().filter_map(name).map(|n| (format!("{n} may sit again"), true)));
        }
        let _ = self.jobs.send(GameRecord {
            room_code: code.to_owned(),
            room_name: room.name.clone(),
            bet: room.bet,
            kind: room.kind.id(),
            instant: g.instant(),
            players,
        });
        for (text, important) in news {
            self.post(code, None, &text, important);
        }
    }

    // ---- clock ----

    /// Called a few times per second.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let watched: HashSet<String> = self.conns.values().filter_map(|c| c.room.clone()).collect();
        let codes: Vec<String> = self.rooms.keys().cloned().collect();
        for code in codes {
            let room = self.rooms.get_mut(&code).unwrap();
            if let Some(g) = &mut room.game {
                if now >= room.deadline {
                    if let (false, Some(s)) = (g.declaring(), &mut room.seats[g.turn().seat]) {
                        s.missed += 1;
                    }
                    let events = g.auto();
                    self.moved(&code, None, events, None);
                }
                continue;
            }
            if room.next_deal.is_some_and(|t| now >= t) && self.deal(&code).is_ok() {
                continue;
            }
            let room = self.rooms.get_mut(&code).unwrap();
            let expired = |t: Option<Instant>| t.is_some_and(|t| now - t > GRACE);
            let mut freed = false;
            for s in &mut room.seats {
                if s.as_ref().is_some_and(|s| expired(s.offline_since)) {
                    *s = None;
                    freed = true;
                }
            }
            if freed {
                room.fix_host();
            }
            if !watched.contains(&code) {
                let since = *room.empty_since.get_or_insert(now);
                if expired(Some(since)) {
                    self.rooms.remove(&code);
                    self.lobby_dirty = true;
                    continue;
                }
            }
            if freed {
                self.broadcast_room(&code);
            }
        }
        if std::mem::take(&mut self.lobby_dirty) {
            let msg = self.lobby_msg();
            for c in self.conns.values() {
                let _ = c.tx.try_send(msg.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_kneels_until_first() {
        let mut k = HashMap::new();
        let game = |places: [i32; 3]| [(1, places[0], false, 0), (2, places[1], false, 0), (3, places[2], false, 0)];
        let knees = |down, games| Knees { down, games };
        assert_eq!(update_kneeling(&mut k, &game([1, 2, 3])), (vec![3], vec![]));
        assert_eq!(update_kneeling(&mut k, &game([3, 1, 2])), (vec![1], vec![]), "second place keeps kneeling");
        assert_eq!((k[&1], k[&2], k[&3]), (knees(true, 1), knees(false, 0), knees(true, 2)));
        assert_eq!(update_kneeling(&mut k, &game([3, 2, 1])), (vec![], vec![3]));
        assert_eq!((k[&1], k[&3]), (knees(true, 2), knees(false, 2)), "the count stays after sitting again");
        // Everyone burned goes down together.
        assert_eq!(update_kneeling(&mut k, &[(1, 1, false, 0), (2, 3, true, 0), (3, 3, true, 0)]), (vec![2, 3], vec![1]));
        assert_eq!((k[&1], k[&2], k[&3]), (knees(false, 2), knees(true, 1), knees(true, 3)));
    }

    #[test]
    fn games_follow_each_other() {
        let (jobs, _records) = mpsc::unbounded_channel();
        let mut hub = Hub::new(jobs, String::new());
        let mut inboxes = vec![];
        let conns: Vec<ConnId> = (1..=3)
            .map(|id| {
                let (tx, rx) = mpsc::channel(10_000);
                inboxes.push(rx);
                hub.connect(User { id, name: format!("p{id}"), avatar: None, points: 1000 }, tx)
            })
            .collect();
        let game = Kind::South;
        let create = ClientMsg::Create { name: "t".into(), private: false, bet: 1, turn_secs: 10, kneel: false, game };
        hub.dispatch(conns[0], create).unwrap();
        let code = hub.rooms.keys().next().unwrap().clone();
        for &c in &conns[1..] {
            hub.dispatch(c, ClientMsg::Join { code: code.clone(), sit: true }).unwrap();
        }
        assert!(hub.rooms[&code].next_deal.is_none(), "the host deals the first game");
        assert!(hub.dispatch(conns[1], ClientMsg::Start).is_err());
        hub.dispatch(conns[0], ClientMsg::Start).unwrap();

        // p1 and p2 are there, p3 never answers.
        let finish = |hub: &mut Hub| {
            while hub.rooms[&code].game.is_some() {
                let room = hub.rooms.get_mut(&code).unwrap();
                room.deadline = Instant::now();
                for s in room.seats.iter_mut().flatten().filter(|s| s.user.id != 3) {
                    s.missed = 0;
                }
                room.seats.iter_mut().flatten().filter(|s| s.user.id == 3).for_each(|s| s.missed = 2);
                hub.tick();
            }
        };
        let expire = |hub: &mut Hub| {
            hub.rooms.get_mut(&code).unwrap().next_deal = Some(Instant::now());
            hub.tick();
        };
        finish(&mut hub);
        let room = &hub.rooms[&code];
        assert!(room.result.is_some() && room.next_deal.is_some());
        assert!(room.seat_of(3).is_none() && room.seat_of(1).is_some() && room.seat_of(2).is_some());
        hub.tick();
        assert!(hub.rooms[&code].result.is_some(), "not before the countdown ends");

        expire(&mut hub);
        finish(&mut hub);
        assert!(hub.dispatch(conns[1], ClientMsg::Pause).is_err());
        hub.dispatch(conns[0], ClientMsg::Pause).unwrap();
        assert!(hub.rooms[&code].next_deal.is_none(), "paused");
        hub.dispatch(conns[0], ClientMsg::Start).unwrap();
        finish(&mut hub);
        assert!(hub.rooms[&code].next_deal.is_some(), "dealing by hand resumes");
        hub.dispatch(conns[1], ClientMsg::Stand).unwrap();
        assert!(hub.rooms[&code].next_deal.is_none(), "one player cannot play");
        hub.dispatch(conns[2], ClientMsg::Sit { seat: 2 }).unwrap();
        assert!(hub.rooms[&code].next_deal.is_some(), "goes on when someone sits down");
    }
}
