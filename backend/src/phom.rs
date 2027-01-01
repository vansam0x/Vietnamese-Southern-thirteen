//! One deal of Phom (Ta La). Pure logic, like `game`.
//!
//! Everyone takes four turns: take a card from the stock or eat the previous
//! discard, then discard. Melds are laid down with the fourth discard.

use crate::game::{Event, Player};
use crate::rules::{rank, Card};
use rand::{seq::SliceRandom, Rng};

const ROUNDS: usize = 4;

/// Ace 1, two 2, ... king 13.
pub fn value(c: Card) -> u32 {
    (rank(c) as u32 + 2) % 13 + 1
}

fn points(cards: &[Card]) -> u32 {
    cards.iter().map(|&c| value(c)).sum()
}

fn is_meld(cards: &[Card]) -> bool {
    let mut v = cards.to_vec();
    v.sort_unstable_by_key(|&c| value(c));
    v.len() >= 3
        && (v.iter().all(|&c| rank(c) == rank(v[0]))
            || v.windows(2).all(|w| w[0] % 4 == w[1] % 4 && value(w[1]) == value(w[0]) + 1))
}

/// Every set and run contained in the hand.
fn melds_in(hand: &[Card]) -> Vec<Vec<Card>> {
    let mut found = vec![];
    for r in 0..13 {
        let same: Vec<Card> = hand.iter().copied().filter(|&c| rank(c) == r).collect();
        if same.len() == 4 {
            for skip in 0..4 {
                found.push(same.iter().copied().enumerate().filter(|&(i, _)| i != skip).map(|(_, c)| c).collect());
            }
        }
        if same.len() >= 3 {
            found.push(same);
        }
    }
    for suit in 0..4 {
        let mut line: Vec<Card> = hand.iter().copied().filter(|&c| c % 4 == suit).collect();
        line.sort_unstable_by_key(|&c| value(c));
        for from in 0..line.len() {
            for to in from + 3..=line.len() {
                if is_meld(&line[from..to]) {
                    found.push(line[from..to].to_vec());
                }
            }
        }
    }
    found
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arrangement {
    pub melds: Vec<Vec<Card>>,
    pub rest: Vec<Card>,
}

/// The arrangement with the lowest `cost` of loose cards. Every eaten card has to
/// sit in a meld of its own; `None` when that is impossible.
fn arrange(hand: &[Card], eaten: &[Card], cost: &dyn Fn(&Arrangement) -> u32) -> Option<Arrangement> {
    fn go(
        all: &[Vec<Card>],
        at: Arrangement,
        eaten: &[Card],
        cost: &dyn Fn(&Arrangement) -> u32,
        best: &mut Option<(u32, Arrangement)>,
    ) {
        if !eaten.iter().any(|c| at.rest.contains(c)) {
            let c = cost(&at);
            if best.as_ref().is_none_or(|(b, _)| c < *b) {
                *best = Some((c, at.clone()));
            }
        }
        for (i, m) in all.iter().enumerate() {
            if m.iter().all(|c| at.rest.contains(c)) && m.iter().filter(|c| eaten.contains(c)).count() <= 1 {
                let mut next = at.clone();
                next.rest.retain(|c| !m.contains(c));
                next.melds.push(m.clone());
                go(&all[i + 1..], next, eaten, cost, best);
            }
        }
    }
    let mut best = None;
    let start = Arrangement { melds: vec![], rest: hand.to_vec() };
    go(&melds_in(hand), start, eaten, cost, &mut best);
    best.map(|(_, mut a)| {
        a.rest.sort_unstable_by_key(|&c| (value(c), c));
        a
    })
}

/// No pair and no two cards of a suit within two steps: nothing to build on.
fn is_dry(hand: &[Card]) -> bool {
    hand.iter().enumerate().all(|(i, &a)| {
        hand[i + 1..].iter().all(|&b| rank(a) != rank(b) && (a % 4 != b % 4 || value(a).abs_diff(value(b)) > 2))
    })
}

#[derive(Default)]
pub struct Board {
    pub discards: Vec<Card>,
    /// (card, who discarded it)
    pub eaten: Vec<(Card, usize)>,
    pub melds: Vec<Vec<Card>>,
    pub laid: bool,
    /// Discards made so far, including those that were eaten.
    turns: usize,
}

impl Board {
    fn eaten_cards(&self) -> Vec<Card> {
        self.eaten.iter().map(|e| e.0).collect()
    }
}

pub struct Phom {
    pub players: Vec<Player>,
    pub boards: Vec<Board>,
    pub turn: usize,
    /// The player on turn still has to draw or eat.
    pub drawing: bool,
    pub stock: Vec<Card>,
    /// Discard the player on turn may eat: (card, who discarded it)
    pub offer: Option<(Card, usize)>,
    pub instant: Option<&'static str>,
    pub over: bool,
    /// Order in which hands were laid down.
    order: Vec<usize>,
    bet: i64,
}

impl Phom {
    pub fn deal(seats: &[(i64, usize)], leader: Option<i64>, bet: i64) -> (Phom, Vec<Event>) {
        let mut rng = rand::rng();
        let mut deck: Vec<Card> = (0..52).collect();
        deck.shuffle(&mut rng);
        let n = seats.len();
        let lead = seats.iter().position(|s| Some(s.0) == leader).unwrap_or_else(|| rng.random_range(0..n));
        let hands = (0..n).map(|i| deck.split_off(deck.len() - if i == lead { 10 } else { 9 })).collect();
        // Exactly enough for four turns each; the leader's first needs no draw.
        deck.truncate(ROUNDS * n - 1);
        Phom::with_hands(seats, hands, deck, lead, bet)
    }

    fn with_hands(
        seats: &[(i64, usize)],
        hands: Vec<Vec<Card>>,
        stock: Vec<Card>,
        lead: usize,
        bet: i64,
    ) -> (Phom, Vec<Event>) {
        let n = seats.len();
        let mut g = Phom {
            players: seats.iter().zip(hands).map(|(&(u, s), h)| Player::new(u, s, h)).collect(),
            boards: (0..n).map(|_| Board::default()).collect(),
            turn: lead,
            drawing: false,
            stock,
            offer: None,
            instant: None,
            over: false,
            order: vec![],
            bet,
        };
        let mut events = vec![];
        for i in (0..n).map(|k| (lead + k) % n) {
            if is_dry(&g.players[i].hand) {
                g.win(i, "a hand without any matching cards", &mut events);
                return (g, events);
            }
        }
        g.check_full(&mut events);
        (g, events)
    }

    pub fn arrangement(&self, i: usize) -> Arrangement {
        let hand = &self.players[i].hand;
        arrange(hand, &self.boards[i].eaten_cards(), &|a| points(&a.rest))
            .unwrap_or_else(|| Arrangement { melds: vec![], rest: hand.clone() })
    }

    pub fn last_turn(&self, i: usize) -> bool {
        self.boards[i].turns + 1 == ROUNDS
    }

    pub fn can_eat(&self, i: usize) -> bool {
        let Some((card, _)) = self.offer else { return false };
        if self.over || !self.drawing || i != self.turn {
            return false;
        }
        let mut hand = self.players[i].hand.clone();
        hand.push(card);
        let mut eaten = self.boards[i].eaten_cards();
        eaten.push(card);
        arrange(&hand, &eaten, &|a| points(&a.rest)).is_some()
    }

    fn check_turn(&self, i: usize, drawing: bool) -> Result<(), &'static str> {
        if self.over || i != self.turn {
            return Err("It is not your turn");
        }
        match (self.drawing, drawing) {
            (true, false) => Err("Draw or eat a card first"),
            (false, true) => Err("You already took a card, now discard one"),
            _ => Ok(()),
        }
    }

    pub fn draw(&mut self, i: usize) -> Result<Vec<Event>, &'static str> {
        self.check_turn(i, true)?;
        let card = self.stock.pop().ok_or("The stock is empty")?;
        Ok(self.take(i, card))
    }

    pub fn eat(&mut self, i: usize) -> Result<Vec<Event>, &'static str> {
        self.check_turn(i, true)?;
        if !self.can_eat(i) {
            return Err("That card does not complete a new meld in your hand");
        }
        let (card, from) = self.offer.unwrap();
        self.boards[from].discards.pop();
        self.boards[i].eaten.push((card, from));
        // The last card before laying down ("chot") is the expensive one.
        let stakes = if self.last_turn(i) { 4 } else { self.boards[i].eaten.len() as i64 };
        self.transfer(from, i, stakes);
        let mut events = vec![Event::Ate { by: i, from, card, stakes }];
        events.extend(self.take(i, card));
        Ok(events)
    }

    fn take(&mut self, i: usize, card: Card) -> Vec<Event> {
        self.players[i].hand.push(card);
        self.players[i].hand.sort_unstable();
        self.drawing = false;
        self.offer = None;
        let mut events = vec![];
        self.check_full(&mut events);
        events
    }

    /// Nine or ten cards in melds win on the spot ("u").
    fn check_full(&mut self, events: &mut Vec<Event>) {
        let i = self.turn;
        let eaten = self.boards[i].eaten_cards();
        let best = arrange(&self.players[i].hand, &eaten, &|a| a.rest.len() as u32);
        if let Some(a) = best.filter(|a| a.rest.len() <= 1) {
            self.boards[i].melds = a.melds;
            self.boards[i].laid = true;
            self.players[i].hand.clear();
            self.win(i, "a full hand of melds", events);
        }
    }

    fn win(&mut self, i: usize, reason: &'static str, events: &mut Vec<Event>) {
        let n = self.players.len();
        self.over = true;
        self.instant = Some(reason);
        events.push(Event::Instant { player: i, reason });
        // Whoever fed the winner three cards pays for the whole table.
        let feeder = (0..n).find(|&f| self.boards[i].eaten.iter().filter(|e| e.1 == f).count() >= 3);
        if let Some(f) = feeder.filter(|_| n > 2) {
            events.push(Event::Feeder { player: f });
        }
        for j in 0..n {
            self.players[j].place = Some(if j == i { 1 } else { n as i32 });
            if j != i {
                self.transfer(feeder.unwrap_or(j), i, 5);
            }
        }
    }

    pub fn discard(&mut self, i: usize, cards: &[Card]) -> Result<Vec<Event>, &'static str> {
        self.check_turn(i, false)?;
        let &[card] = cards else { return Err("Choose exactly one card to discard") };
        let mut hand = self.players[i].hand.clone();
        let at = hand.iter().position(|&c| c == card).ok_or("You do not hold this card")?;
        hand.remove(at);
        if !self.may_discard(i, card) {
            return Err("That card belongs to a meld with a card you ate");
        }
        self.players[i].hand = hand;
        self.boards[i].discards.push(card);
        self.boards[i].turns += 1;
        let mut events = vec![];
        if self.boards[i].turns == ROUNDS {
            events.push(self.lay_down(i));
        }
        let next = (i + 1) % self.players.len();
        if self.boards[next].turns == ROUNDS {
            self.finish();
        } else {
            self.turn = next;
            self.drawing = true;
            self.offer = Some((card, i));
        }
        Ok(events)
    }

    /// Adds loose cards to melds that are already on the table ("gui bai").
    fn send(&self, loose: &[Card]) -> Vec<(Card, usize, usize)> {
        let mut melds: Vec<(usize, usize, Vec<Card>)> = vec![];
        for (p, b) in self.boards.iter().enumerate() {
            melds.extend(b.melds.iter().cloned().enumerate().map(|(m, cards)| (p, m, cards)));
        }
        let mut loose = loose.to_vec();
        let mut sent = vec![];
        loop {
            let fit = loose.iter().enumerate().find_map(|(k, &c)| {
                let m = melds.iter().position(|(_, _, cards)| {
                    let mut v = cards.clone();
                    v.push(c);
                    is_meld(&v)
                })?;
                Some((k, m))
            });
            let Some((k, m)) = fit else { return sent };
            let c = loose.remove(k);
            melds[m].2.push(c);
            sent.push((c, melds[m].0, melds[m].1));
        }
    }

    fn lay_down(&mut self, i: usize) -> Event {
        // Without a meld of your own you may not add to anyone else's.
        let cost = |a: &Arrangement| {
            let sent: u32 = if a.melds.is_empty() { 0 } else { self.send(&a.rest).iter().map(|s| value(s.0)).sum() };
            points(&a.rest) - sent + if a.melds.is_empty() { 1000 } else { 0 }
        };
        let a = arrange(&self.players[i].hand, &self.boards[i].eaten_cards(), &cost)
            .expect("discards keep eaten cards in melds");
        let sent = if a.melds.is_empty() { vec![] } else { self.send(&a.rest) };
        let mut rest = a.rest;
        for (card, p, m) in sent {
            rest.retain(|&c| c != card);
            self.boards[p].melds[m].push(card);
            self.boards[p].melds[m].sort_unstable_by_key(|&c| (value(c), c));
        }
        let made = !a.melds.is_empty();
        self.boards[i].melds = a.melds;
        self.boards[i].laid = true;
        self.players[i].hand = rest;
        self.order.push(i);
        Event::LaidDown { player: i, points: made.then(|| points(&self.players[i].hand)) }
    }

    /// Loose points after laying down; `None` without a meld.
    pub fn score(&self, i: usize) -> Option<u32> {
        let b = &self.boards[i];
        (b.laid && !b.melds.is_empty()).then(|| points(&self.players[i].hand))
    }

    fn finish(&mut self) {
        self.over = true;
        let mut ranking = self.order.clone();
        // Stable sort: on equal points whoever laid down first is ahead.
        ranking.sort_by_key(|&i| self.score(i).unwrap_or(u32::MAX));
        let first = ranking[0];
        for (k, &i) in ranking.iter().enumerate() {
            self.players[i].place = Some(k as i32 + 1);
            if k > 0 {
                let burned = self.score(i).is_none();
                self.players[i].cong = burned;
                self.transfer(i, first, if burned { 4 } else { k as i64 });
            }
        }
    }

    fn transfer(&mut self, from: usize, to: usize, stakes: i64) {
        self.players[from].delta -= stakes * self.bet;
        self.players[to].delta += stakes * self.bet;
    }

    pub fn auto(&mut self) -> Vec<Event> {
        let i = self.turn;
        if self.drawing {
            return self.draw(i).expect("the stock covers every turn");
        }
        let card = self.suggest_discard(i).expect("some card can always be discarded");
        self.discard(i, &[card]).expect("suggestions are legal")
    }

    /// Leaves the eaten cards in melds?
    fn may_discard(&self, i: usize, card: Card) -> bool {
        let eaten = self.boards[i].eaten_cards();
        let hand: Vec<Card> = self.players[i].hand.iter().copied().filter(|&c| c != card).collect();
        !eaten.contains(&card) && arrange(&hand, &eaten, &|a| points(&a.rest)).is_some()
    }

    /// Highest loose card that builds on nothing, then any loose card, then whatever can go.
    pub fn suggest_discard(&self, i: usize) -> Option<Card> {
        if self.over || self.drawing || i != self.turn {
            return None;
        }
        let a = self.arrangement(i);
        let lonely = |c: &&Card| {
            self.last_turn(i) || a.rest.iter().all(|o| o == *c || is_dry(&[**c, *o]))
        };
        let loose = a.rest.iter().rev();
        let choices = loose.clone().filter(lonely).chain(loose.clone()).chain(a.melds.iter().flatten());
        choices.copied().find(|&c| self.may_discard(i, c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::cards;

    fn game(hands: &[&str], stock: &str) -> Phom {
        let seats: Vec<_> = (0..hands.len()).map(|i| (i as i64, i)).collect();
        // The stock is drawn from the end.
        let stock = stock.split_whitespace().rev().map(|c| cards(c)[0]).collect();
        Phom::with_hands(&seats, hands.iter().map(|h| cards(h)).collect(), stock, 0, 10).0
    }
    fn best(hand: &str, eaten: &str) -> Option<Arrangement> {
        arrange(&cards(hand), &cards(eaten), &|a| points(&a.rest))
    }

    #[test]
    fn values_and_melds() {
        assert_eq!(["As", "2s", "3s", "10s", "Ks"].map(|c| value(cards(c)[0])), [1, 2, 3, 10, 13]);
        assert!(is_meld(&cards("As 2s 3s")) && is_meld(&cards("Js Qs Ks")) && is_meld(&cards("5s 5h 5d")));
        assert!(!is_meld(&cards("Qs Ks As")), "the ace is low");
        assert!(!is_meld(&cards("3s 4s 5h")) && !is_meld(&cards("3s 4s")));
    }

    #[test]
    fn arranges_for_fewest_points() {
        // 5s fits both the set and the run; the run with the king-side card is not available.
        let a = best("3s 4s 5s 5h 5d Ks", "").unwrap();
        assert_eq!(points(&a.rest), 13 + 7);
        let a = best("3s 4s 5s 6s 5h 5d 5c", "").unwrap();
        assert_eq!(a.rest, cards("6s").into_iter().filter(|_| false).collect::<Vec<_>>(), "3456 and 555");
        // An eaten card forces the meld it belongs to.
        let a = best("3s 4s 5s 5h 5d Ks", "3s").unwrap();
        assert_eq!(a.melds, [cards("3s 4s 5s")]);
        assert!(best("3s 4s 5s 6s Kd", "3s 6s").is_none(), "one eaten card per meld");
        assert!(best("3s 4s 5h", "3s").is_none());
    }

    const A: &str = "3s 4s 9h Jd Qc 2h 6d 8c Kd As";
    const B: &str = "5h 6h 9d 9c Ks 2c 3d Jh Qs";

    #[test]
    fn eating_pays_and_binds() {
        let mut g = game(&[A, B], "7c 7d 10c 4d 4h 8d 10d");
        assert!(g.draw(0).is_err(), "the leader starts with ten cards");
        assert!(g.discard(0, &cards("3s 4s")).is_err());
        g.discard(0, &cards("9h")).unwrap();
        assert!(g.discard(1, &cards("Ks")).is_err(), "take a card first");
        assert!(g.can_eat(1) && !g.can_eat(0));
        g.eat(1).unwrap();
        assert_eq!((g.players[0].delta, g.players[1].delta), (-10, 10));
        assert!(g.boards[0].discards.is_empty());
        assert!(g.discard(1, &cards("9h")).is_err());
        assert!(g.discard(1, &cards("9d")).is_err(), "would break the eaten meld");
        g.discard(1, &cards("Ks")).unwrap();
        assert!(!g.can_eat(0));
        assert!(g.eat(0).is_err());
        g.draw(0).unwrap();
        assert_eq!(g.players[0].hand.len(), 10);
    }

    #[test]
    fn full_hand_wins_and_feeder_pays() {
        let g = game(&["3s 4s 5s 9h 9d 9c Jh Qh Kh 2d", B, "4c 4d 7h 8h Qd Kc 3h As 10s"], "");
        assert!(g.over);
        assert_eq!(g.players.iter().map(|p| p.delta).collect::<Vec<_>>(), [100, -50, -50]);

        let mut g = game(&[A, B, "4c 4d 7h 8h Qd Kc 3h As 10s"], "");
        g.boards[1].eaten = vec![(0, 0), (1, 0), (2, 0)];
        g.win(1, "test", &mut vec![]);
        assert_eq!(g.players.iter().map(|p| p.delta).collect::<Vec<_>>(), [-100, 100, 0]);
    }

    #[test]
    fn sending_cards_needs_an_own_meld() {
        let mut g = game(&[A, B], "");
        g.boards[0].melds = vec![cards("10s 10h 10d"), cards("3s 4s 5s")];
        g.players[1].hand = cards("10c 6s 7s Kh");
        assert_eq!(g.lay_down(1), Event::LaidDown { player: 1, points: None });
        assert_eq!(g.players[1].hand.len(), 4);
        g.boards[1] = Board::default();
        g.players[1].hand = cards("10c 6s 7s Kh 2h 2d 2c");
        assert_eq!(g.lay_down(1), Event::LaidDown { player: 1, points: Some(13) });
        assert_eq!(g.boards[0].melds, [cards("10s 10c 10d 10h"), cards("3s 4s 5s 6s 7s")]);
    }

    #[test]
    fn dry_hands() {
        assert!(is_dry(&cards("As 4s 7s 10s 2h 5h 8h 3d 6d")));
        assert!(!is_dry(&cards("As 3s")) && !is_dry(&cards("5s 5h")));
    }

    #[test]
    fn random_games_terminate_zero_sum() {
        let (mut eaten, mut instant) = (0, 0);
        for k in 0..3000 {
            let n = 2 + k % 3;
            let seats: Vec<_> = (0..n).map(|i| (i as i64, i)).collect();
            let (mut g, _) = Phom::deal(&seats, None, 10);
            let mut steps = 0;
            while !g.over {
                let i = g.turn;
                if g.can_eat(i) {
                    g.eat(i).unwrap();
                    eaten += 1;
                } else {
                    g.auto();
                }
                let held: usize = g.players.iter().map(|p| p.hand.len()).sum();
                let table: usize =
                    g.boards.iter().map(|b| b.discards.len() + b.melds.iter().map(Vec::len).sum::<usize>()).sum();
                if !g.over {
                    assert_eq!(held + table + g.stock.len(), 9 * n + 1 + 4 * n - 1, "no card lost or doubled");
                }
                steps += 1;
                assert!(steps <= 8 * n);
            }
            instant += g.instant.is_some() as usize;
            assert_eq!(g.players.iter().map(|p| p.delta).sum::<i64>(), 0);
            let mut places: Vec<_> = g.players.iter().map(|p| p.place.unwrap()).collect();
            places.sort_unstable();
            assert_eq!(places[0], 1);
            assert_eq!(places[n - 1], n as i32);
        }
        assert!(eaten > 500 && instant > 0);
    }
}
