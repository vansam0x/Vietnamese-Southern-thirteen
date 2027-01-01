//! One deal of a shedding game (Tien Len or Sam). Pure logic: knows nothing about
//! the network or clocks.

use crate::rules::{Variant::*, *};
use rand::seq::SliceRandom;

pub struct Player {
    pub user_id: i64,
    pub seat: usize,
    pub hand: Vec<Card>,
    /// Passed in the current trick.
    pub passed: bool,
    /// Already declined to beat the combination currently on the table.
    declined: bool,
    played: bool,
    /// Burned ("cong"): had not played a single card when someone went out first.
    pub cong: bool,
    /// Finishing place, starting at 1.
    pub place: Option<i32>,
    pub delta: i64,
}

impl Player {
    pub fn new(user_id: i64, seat: usize, mut hand: Vec<Card>) -> Self {
        hand.sort_unstable();
        Player {
            user_id,
            seat,
            hand,
            passed: false,
            declined: false,
            played: false,
            cong: false,
            place: None,
            delta: 0,
        }
    }

    pub fn active(&self) -> bool {
        self.place.is_none() && !self.cong
    }
}

pub struct Move {
    pub player: usize,
    pub cards: Vec<Card>,
    pub combo: Combo,
}

/// Open chain of chops: the last victim pays the whole chain to the last chopper.
struct Chop {
    amount: i64,
    from: usize,
    to: usize,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    /// Sam: bets on shedding every card unanswered.
    Declared { player: usize },
    DeclarerBeaten { by: usize, player: usize },
    DeclarerWon { player: usize },
    /// Phom
    Ate { by: usize, from: usize, card: Card, stakes: i64 },
    LaidDown { player: usize, points: Option<u32> },
    Feeder { player: usize },
    Chop { by: usize, from: usize },
    Out { player: usize, place: i32 },
    Cong { player: usize },
    Instant { player: usize, reason: &'static str },
}

pub struct Game {
    pub players: Vec<Player>,
    pub turn: usize,
    /// Combinations played in the current trick.
    pub pile: Vec<Move>,
    /// Card that must be part of the very first move.
    pub must_include: Option<Card>,
    pub instant: Option<&'static str>,
    pub over: bool,
    pub variant: Variant,
    /// Sam: who still has to say whether they declare. `None` once play has begun.
    pub declaring: Option<Vec<bool>>,
    pub declarer: Option<usize>,
    bet: i64,
    chop: Option<Chop>,
    finished: i32,
}

impl Game {
    /// `seats`: (user_id, seat) in playing order. `leader`: winner of the previous game.
    pub fn deal(variant: Variant, seats: &[(i64, usize)], leader: Option<i64>, bet: i64) -> (Game, Vec<Event>) {
        let mut deck: Vec<Card> = (0..52).collect();
        // ThreadRng is a CSPRNG, so deals are not predictable.
        deck.shuffle(&mut rand::rng());
        let hands = deck.chunks(if variant == Sam { 10 } else { 13 }).take(seats.len()).map(<[_]>::to_vec).collect();
        Game::with_hands(variant, seats, hands, leader, bet)
    }

    pub fn with_hands(
        variant: Variant,
        seats: &[(i64, usize)],
        hands: Vec<Vec<Card>>,
        leader: Option<i64>,
        bet: i64,
    ) -> (Game, Vec<Event>) {
        let players: Vec<Player> = seats
            .iter()
            .zip(hands)
            .map(|(&(user_id, seat), hand)| Player::new(user_id, seat, hand))
            .collect();
        let (turn, must_include) = match players.iter().position(|p| Some(p.user_id) == leader) {
            Some(i) => (i, None),
            None => {
                let i = (0..players.len()).min_by_key(|&i| players[i].hand[0]).unwrap();
                (i, (variant != Sam).then(|| players[i].hand[0]))
            }
        };
        let mut g = Game {
            players,
            turn,
            pile: vec![],
            must_include,
            instant: None,
            over: false,
            variant,
            declaring: (variant == Sam).then(|| vec![true; seats.len()]),
            declarer: None,
            bet,
            chop: None,
            finished: 0,
        };
        let n = g.players.len();
        let mut events = vec![];
        for i in (0..n).map(|k| (turn + k) % n) {
            if let Some(reason) = instant_win(&g.players[i].hand, variant) {
                events.push(Event::Instant { player: i, reason });
                g.instant = Some(reason);
                g.declaring = None;
                g.sweep(i, if variant == Sam { 20 } else { 4 });
                break;
            }
        }
        (g, events)
    }

    /// `i` beats everyone at once: each opponent pays and shares last place.
    fn sweep(&mut self, i: usize, stakes: i64) {
        self.over = true;
        for j in 0..self.players.len() {
            self.players[j].place = Some(if j == i { 1 } else { self.players.len() as i32 });
            self.transfer(j, i, stakes * self.bet);
        }
    }

    /// Sam: answer before the first card. The first to declare takes the lead.
    pub fn declare(&mut self, i: usize, yes: bool) -> Result<Vec<Event>, &'static str> {
        let waiting = self.declaring.as_mut().ok_or("Play has already begun")?;
        if !std::mem::take(&mut waiting[i]) {
            return Err("You have already answered");
        }
        if yes {
            self.declarer = Some(i);
            self.turn = i;
        }
        if yes || !waiting.contains(&true) {
            self.declaring = None;
        }
        Ok(if yes { vec![Event::Declared { player: i }] } else { vec![] })
    }

    /// North: a lone two can never be played, going out on one is not allowed.
    fn stuck(&self, i: usize) -> bool {
        self.variant == North && matches!(self.players[i].hand[..], [c] if rank(c) == TWO)
    }

    /// Would these (sorted, distinct) cards be a legal answer to the table, turn aside?
    fn check(&self, i: usize, cards: &[Card]) -> Result<Combo, &'static str> {
        if cards.is_empty() {
            return Err("Select cards to play");
        }
        if !cards.iter().all(|c| self.players[i].hand.contains(c)) {
            return Err("You do not hold these cards");
        }
        let combo = classify(cards, self.variant).ok_or("These cards do not form a valid combination")?;
        if self.must_include.is_some_and(|c| !cards.contains(&c)) {
            return Err("The first move must include the lowest card dealt");
        }
        let goes_out = cards.len() == self.players[i].hand.len();
        if self.variant == North && goes_out && (rank(combo.top) == TWO || combo.kind == Kind::Quad) {
            return Err("You may not go out on a 2 or four of a kind");
        }
        if self.variant == Sam && combo.kind == Kind::Single && !goes_out {
            let n = self.players.len();
            let next = (1..n).map(|k| &self.players[(i + k) % n]).find(|p| !p.passed);
            let best = self.players[i].hand.last().map(|&c| rank(c));
            if next.is_some_and(|p| p.hand.len() == 1) && Some(rank(combo.top)) != best {
                return Err("The next player has one card left, so a single must be your highest");
            }
        }
        if let Some(last) = self.pile.last() {
            if !combo.beats(&last.combo, self.variant) {
                return Err("This does not beat the cards on the table");
            }
            if self.players[i].passed && !(combo.kind == Kind::PairRun && combo.len >= 8) {
                return Err("You passed, so you can only chop with four consecutive pairs");
            }
        }
        Ok(combo)
    }

    /// For every card in hand, the cheapest legal answer that contains it, cheapest
    /// answer first. Cards that cannot be played now are missing. Empty when leading.
    pub fn options(&self, i: usize) -> Vec<(Card, Vec<Card>)> {
        let (Some(last), true) = (self.pile.last(), self.players[i].active() && !self.over) else {
            return vec![];
        };
        if last.player == i {
            return vec![];
        }
        let hand = &self.players[i].hand;
        let mut found: Vec<(bool, Card, Card, Vec<Card>)> = hand
            .iter()
            .filter_map(|&c| {
                candidates(hand, c, last.combo.len, self.variant)
                    .into_iter()
                    .filter_map(|cards| self.check(i, &cards).ok().map(|k| (k.is_bomb(), k.top, c, cards)))
                    .min()
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, _, c, cards)| (c, cards)).collect()
    }

    pub fn play(&mut self, i: usize, mut cards: Vec<Card>) -> Result<Vec<Event>, &'static str> {
        if self.declaring.is_some() {
            return Err("Waiting for everyone to say whether they declare Sam");
        }
        if self.over || i != self.turn {
            return Err("It is not your turn");
        }
        cards.sort_unstable();
        cards.dedup();
        let combo = self.check(i, &cards)?;
        let mut events = vec![];
        if let Some(last) = self.pile.last().filter(|_| combo.is_bomb()) {
            let (from, value) = (last.player, chop_value(&last.cards, &last.combo, self.variant));
            let amount = self.chop.as_ref().map_or(0, |c| c.amount) + value * self.bet;
            self.chop = Some(Chop { amount, from, to: i });
            events.push(Event::Chop { by: i, from });
        }
        self.must_include = None;
        let p = &mut self.players[i];
        p.hand.retain(|c| !cards.contains(c));
        p.played = true;
        let out = p.hand.is_empty();
        self.pile.push(Move { player: i, cards, combo });
        for p in &mut self.players {
            p.declined = false;
        }
        if let Some(d) = self.declarer {
            if i != d {
                self.chop = None;
                self.over = true;
                events.push(Event::DeclarerBeaten { by: i, player: d });
                let n = self.players.len();
                for j in 0..n {
                    self.players[j].place = Some(if j == i { 1 } else if j == d { n } else { n - 1 } as i32);
                    self.transfer(d, j, 20 * self.bet);
                }
                return Ok(events);
            }
            if out {
                events.push(Event::DeclarerWon { player: d });
                self.sweep(d, 20);
                return Ok(events);
            }
        }
        if out {
            self.finished += 1;
            self.players[i].place = Some(self.finished);
            events.push(Event::Out { player: i, place: self.finished });
            if self.variant == Sam {
                self.finish_sam(i, &mut events);
                return Ok(events);
            }
            if self.finished == 1 && self.variant == South {
                for (j, p) in self.players.iter_mut().enumerate() {
                    if !p.played {
                        p.cong = true;
                        events.push(Event::Cong { player: j });
                    }
                }
            }
            if self.players.iter().filter(|p| p.active()).count() <= 1 {
                self.finish();
                return Ok(events);
            }
        }
        self.advance();
        Ok(events)
    }

    pub fn pass(&mut self, i: usize) -> Result<(), &'static str> {
        if self.over || self.declaring.is_some() || i != self.turn {
            return Err("It is not your turn");
        }
        if self.pile.is_empty() {
            return Err("You are leading and cannot pass");
        }
        self.players[i].passed = true;
        self.players[i].declined = true;
        self.advance();
        Ok(())
    }

    /// Move for a player who ran out of time: lowest card when leading, otherwise pass.
    pub fn auto(&mut self) -> Vec<Event> {
        if self.declaring.take().is_some() {
            return vec![];
        }
        let i = self.turn;
        if !self.pile.is_empty() {
            self.pass(i).expect("passing is legal while the pile is not empty");
            return vec![];
        }
        // Sam may demand the highest single instead of the lowest.
        let hand = &self.players[i].hand;
        let (low, high) = (hand[0], hand[hand.len() - 1]);
        self.play(i, vec![low]).or_else(|_| self.play(i, vec![high])).expect("a single is always a legal lead")
    }

    fn advance(&mut self) {
        let n = self.players.len();
        let last = self.pile.last().expect("advance is only called with cards on the table");
        let (owner, combo) = (last.player, last.combo);
        // A player who passed may still chop when holding four consecutive pairs.
        let next = (1..n).map(|k| (self.turn + k) % n).find(|&j| {
            let p = &self.players[j];
            j != owner
                && p.active()
                && !self.stuck(j)
                && (!p.passed
                    || (self.variant == South && !p.declined && has_long_run_beating(&p.hand, &combo)))
        });
        if let Some(j) = next {
            self.turn = j;
            return;
        }
        // Trick over. If its owner already went out, the next player inherits the lead.
        self.settle_chop();
        let lead = (0..n).map(|k| (owner + k) % n).find(|&j| self.players[j].active() && !self.stuck(j));
        let Some(lead) = lead else {
            // North: everyone left is sitting on a lone two.
            return self.finish();
        };
        self.turn = lead;
        self.pile.clear();
        for p in &mut self.players {
            p.passed = false;
            p.declined = false;
        }
    }

    /// First one out collects a stake per card left, more from those who never played.
    fn finish_sam(&mut self, winner: usize, events: &mut Vec<Event>) {
        self.settle_chop();
        self.over = true;
        let left: Vec<usize> = self.players.iter().map(|p| p.hand.len()).collect();
        for j in (0..left.len()).filter(|&j| j != winner) {
            let p = &mut self.players[j];
            // Equal hands share the worse place.
            p.place = Some(left.iter().filter(|&&n| n <= left[j]).count() as i32);
            p.cong = !p.played;
            let stakes = if p.cong { 15 } else { left[j] as i64 } + stuck_value(&p.hand, Sam);
            if p.cong {
                events.push(Event::Cong { player: j });
            }
            self.transfer(j, winner, stakes * self.bet);
        }
    }

    fn settle_chop(&mut self) {
        if let Some(c) = self.chop.take() {
            self.transfer(c.from, c.to, c.amount);
        }
    }

    fn transfer(&mut self, from: usize, to: usize, amount: i64) {
        self.players[from].delta -= amount;
        self.players[to].delta += amount;
    }

    fn finish(&mut self) {
        self.settle_chop();
        self.over = true;
        let n = self.players.len();
        for p in self.players.iter_mut().filter(|p| p.active()) {
            self.finished += 1;
            p.place = Some(self.finished);
        }
        let shares: &[i64] = match self.finished {
            4 => &[2, 1, -1, -2],
            3 => &[2, 0, -2],
            2 => &[1, -1],
            _ => &[0],
        };
        for p in &mut self.players {
            match p.place {
                Some(k) => p.delta += shares[k as usize - 1] * self.bet,
                None => p.place = Some(n as i32),
            }
        }
        let first = self.players.iter().position(|p| p.place == Some(1)).unwrap();
        for j in 0..n {
            let p = &self.players[j];
            let owed = stuck_value(&p.hand, self.variant) + if p.cong { 3 } else { 0 };
            self.transfer(j, first, owed * self.bet);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::cards;

    fn game(hands: &[&str], leader: Option<i64>) -> Game {
        game_of(South, hands, leader)
    }

    fn game_of(v: Variant, hands: &[&str], leader: Option<i64>) -> Game {
        let seats: Vec<_> = (0..hands.len()).map(|i| (i as i64, i)).collect();
        Game::with_hands(v, &seats, hands.iter().map(|h| cards(h)).collect(), leader, 10).0
    }

    #[test]
    fn first_move_needs_lowest_card() {
        let mut g = game(&["4s 5s", "3s 9h"], None);
        assert_eq!(g.turn, 1);
        assert!(g.pass(1).is_err());
        assert!(g.play(1, cards("9h")).is_err());
        assert!(g.play(0, cards("4s")).is_err());
        g.play(1, cards("3s")).unwrap();
        assert_eq!(g.turn, 0);
    }

    #[test]
    fn winner_leads_freely_and_passed_players_stay_out() {
        let mut g = game(&["4s 9s Ks", "3s 9h Kh", "5s 10s As"], Some(0));
        g.play(0, cards("9s")).unwrap();
        g.pass(1).unwrap();
        g.play(2, cards("10s")).unwrap();
        g.play(0, cards("Ks")).unwrap();
        assert_eq!(g.turn, 2, "player 1 passed");
        g.pass(2).unwrap();
        assert_eq!(g.turn, 0);
        assert!(g.pile.is_empty());
    }

    #[test]
    fn rejects_foreign_cards() {
        let mut g = game(&["4s 9s", "3s 9h"], Some(0));
        assert!(g.play(0, cards("9h")).is_err());
        assert!(g.play(0, vec![200]).is_err());
        assert!(g.play(0, vec![]).is_err());
    }

    #[test]
    fn next_player_inherits_lead_and_scores_are_zero_sum() {
        let mut g = game(&["4s 2h", "5s 6s", "7s 8s 9s"], Some(0));
        g.play(0, cards("4s")).unwrap();
        g.play(1, cards("5s")).unwrap();
        g.play(2, cards("7s")).unwrap();
        let ev = g.play(0, cards("2h")).unwrap();
        assert_eq!(ev, vec![Event::Out { player: 0, place: 1 }]);
        g.pass(1).unwrap();
        g.pass(2).unwrap();
        assert_eq!(g.turn, 1, "inherits the lead");
        g.play(1, cards("6s")).unwrap();
        assert!(g.over);
        let d: Vec<_> = g.players.iter().map(|p| p.delta).collect();
        assert_eq!(d, [20, 0, -20]);
    }

    #[test]
    fn stacked_chop_is_paid_by_last_victim() {
        let mut g = game(
            &["2h 3s", "4s 4c 5s 5c 6s 6c 7h", "9s 9c 9d 9h Ks"],
            Some(0),
        );
        g.play(0, cards("2h")).unwrap();
        g.play(1, cards("4s 4c 5s 5c 6s 6c")).unwrap();
        g.play(2, cards("9s 9c 9d 9h")).unwrap();
        g.pass(0).unwrap();
        g.pass(1).unwrap();
        // red two (2) + three-pair run (3) = 5 stakes
        let d: Vec<_> = g.players.iter().map(|p| p.delta).collect();
        assert_eq!(d, [0, -50, 50]);
        assert_eq!(g.turn, 2);
    }

    #[test]
    fn four_pair_run_chops_after_passing() {
        let mut g = game(&["Qs 2h 3s", "4s 4c 5s 5c 6s 6c 7s 7c 8h"], Some(0));
        g.play(0, cards("Qs")).unwrap();
        g.pass(1).unwrap();
        assert_eq!(g.turn, 0, "a queen cannot be chopped, trick over");
        let mut g = game(&["Qs 2h 3s", "4s 4c 5s 5c 6s 6c 7s 7c 8h", "Ks 3c"], Some(0));
        g.play(0, cards("Qs")).unwrap();
        g.pass(1).unwrap();
        g.play(2, cards("Ks")).unwrap();
        g.play(0, cards("2h")).unwrap();
        assert_eq!(g.turn, 1, "gets another turn despite having passed");
        assert!(g.play(1, cards("8h")).is_err());
        g.play(1, cards("4s 4c 5s 5c 6s 6c 7s 7c")).unwrap();
        g.pass(2).unwrap();
        g.pass(0).unwrap();
        assert_eq!(g.turn, 1);
        assert!(g.pile.is_empty());
    }

    #[test]
    fn cong_pays_extra() {
        let mut g = game(&["4s", "3s 2s", "3c 5c"], Some(0));
        let ev = g.play(0, cards("4s")).unwrap();
        assert!(ev.contains(&Event::Cong { player: 1 }));
        assert!(g.over);
        let d: Vec<_> = g.players.iter().map(|p| p.delta).collect();
        assert_eq!(d, [70, -40, -30]);
    }

    #[test]
    fn instant_win_ends_at_deal() {
        let g = game(&["3s 4s 5s 6s 7s 8s 9s 10s Js Qs Ks As 2s", "3c 4c", "5c 6c"], None);
        assert!(g.over);
        assert_eq!(g.players.iter().map(|p| p.delta).collect::<Vec<_>>(), [80, -40, -40]);
        assert_eq!(g.players.iter().map(|p| p.place).collect::<Vec<_>>(), [Some(1), Some(3), Some(3)]);
    }

    #[test]
    fn options_complete_the_combination() {
        let of = |g: &Game, i: usize, c: &str| {
            g.options(i).into_iter().find(|(k, _)| *k == cards(c)[0]).map(|(_, v)| v)
        };
        // Pair on the table: one click takes the whole pair.
        let mut g = game(&["5s 5c 3h", "4s 4h 8s 8c 8h Ks 2d"], Some(0));
        g.play(0, cards("5s 5c")).unwrap();
        assert_eq!(of(&g, 1, "8s"), Some(cards("8s 8c")));
        assert_eq!(of(&g, 1, "8h"), Some(cards("8s 8h")));
        assert_eq!(of(&g, 1, "4s"), None, "too low");
        assert_eq!(of(&g, 1, "Ks"), None, "no pair");
        // Same rank needs the higher suit.
        let mut g = game(&["5s 5d 3h", "5c 5h 9s"], Some(0));
        g.play(0, cards("5s 5d")).unwrap();
        assert_eq!(of(&g, 1, "5c"), Some(cards("5c 5h")));
        // Straights, including the top card's suit.
        let mut g = game(&["4s 5s 6d 3h", "4c 5c 6c 6h 7s 9s"], Some(0));
        g.play(0, cards("4s 5s 6d")).unwrap();
        assert_eq!(of(&g, 1, "4c"), Some(cards("4c 5c 6h")));
        assert_eq!(of(&g, 1, "6c"), Some(cards("5c 6c 7s")));
        assert_eq!(of(&g, 1, "9s"), None);
        // Bombs on a two.
        let mut g = game(&["2s 3h", "4c 5c 6c 9s 9c 9d 9h 5d 4d 6d"], Some(0));
        g.play(0, cards("2s")).unwrap();
        assert_eq!(of(&g, 1, "9d"), Some(cards("9s 9c 9d 9h")));
        assert_eq!(of(&g, 1, "5d"), Some(cards("4c 4d 5c 5d 6c 6d")));
        // Strict suits in the North, low straights in Sam.
        let mut g = game_of(North, &["4h 5h 6h 3s", "7h 5d 6h 8d 8h 9h 7d"], Some(0));
        g.play(0, cards("4h 5h 6h")).unwrap();
        assert_eq!(of(&g, 1, "7h"), Some(cards("6h 7h 8h")));
        assert_eq!(of(&g, 1, "7d"), None);
        let mut g = game_of(Sam, &["As 2s 3s 9s", "2h 3h 4h 4d"], Some(0));
        g.declaring = None;
        g.play(0, cards("As 2s 3s")).unwrap();
        assert_eq!(of(&g, 1, "2h"), Some(cards("2h 3h 4d")));
    }

    /// Compare with trying every subset of the hand.
    #[test]
    fn options_miss_nothing() {
        for v in [South, North, Sam] {
            for _ in 0..60 {
                let (mut g, _) = Game::deal(v, &[(0, 0), (1, 1)], None, 1);
                g.declaring = None;
                while !g.over {
                    let (i, j) = (g.turn, 1 - g.turn);
                    let hand = g.players[i].hand.clone();
                    if !g.pile.is_empty() {
                        let options = g.options(i);
                        let mut playable = 0u64;
                        for mask in 1u32..1 << hand.len() {
                            let pick: Vec<Card> =
                                (0..hand.len()).filter(|b| mask >> b & 1 == 1).map(|b| hand[b]).collect();
                            if g.check(i, &pick).is_ok() {
                                playable |= pick.iter().fold(0, |m, c| m | 1 << c);
                            }
                        }
                        let offered = options.iter().fold(0u64, |m, (c, _)| m | 1 << c);
                        assert_eq!(offered, playable, "{v:?} {hand:?} on {:?}", g.pile.last().unwrap().cards);
                        assert!(options.iter().all(|(c, o)| o.contains(c)));
                        match options.first() {
                            Some((_, o)) if rand::random_bool(0.8) => g.play(i, o.clone()).map(drop).unwrap(),
                            _ => g.pass(i).unwrap(),
                        }
                        continue;
                    }
                    // Lead something longer than a single when there is one.
                    let lead = (0..30)
                        .filter_map(|_| {
                            let c = hand[rand::random_range(0..hand.len())];
                            let n = rand::random_range(1..=5);
                            candidates(&hand, c, n, v).into_iter().find(|p| p.len() == n && g.check(i, p).is_ok())
                        })
                        .next();
                    match lead {
                        Some(cards) => drop(g.play(i, cards).unwrap()),
                        None => drop(g.auto()),
                    }
                    let _ = j;
                }
            }
        }
    }

    fn deltas(g: &Game) -> Vec<i64> {
        g.players.iter().map(|p| p.delta).collect()
    }
    fn places(g: &Game) -> Vec<i32> {
        g.players.iter().map(|p| p.place.unwrap()).collect()
    }

    #[test]
    fn north_never_goes_out_on_a_two() {
        let mut g = game_of(North, &["5s 2s", "7h 8h", "9d 10c"], Some(0));
        g.play(0, cards("5s")).unwrap();
        assert!(g.play(1, cards("7h")).is_err(), "wrong suit");
        g.pass(1).unwrap();
        g.pass(2).unwrap();
        assert_eq!(g.turn, 1, "player 0 holds a lone two and is skipped");
        g.play(1, cards("7h")).unwrap();
        g.pass(2).unwrap();
        g.play(1, cards("8h")).unwrap();
        g.pass(2).unwrap();
        g.play(2, cards("9d")).unwrap();
        g.play(2, cards("10c")).unwrap();
        assert!(g.over);
        assert_eq!(places(&g), [3, 1, 2]);
        assert_eq!(deltas(&g), [-30, 30, 0], "last place pays 2 stakes plus 1 for the black two");

        let mut g = game_of(North, &["3s 2s", "4h 2h"], Some(0));
        assert!(g.play(0, cards("2s")).is_ok(), "a two that is not the last card is fine");
        g.pass(1).unwrap();
        g.play(0, cards("3s")).unwrap();
        assert!(g.over);

        let mut g = game_of(North, &["3s 2s", "4h 2h"], Some(0));
        g.play(0, cards("3s")).unwrap();
        g.play(1, cards("2h")).unwrap();
        g.play(1, cards("4h")).unwrap();
        assert!(g.over);

        let mut g = game_of(North, &["3s 2s", "4s 2h"], Some(0));
        g.play(0, cards("3s")).unwrap();
        g.play(1, cards("4s")).unwrap();
        assert!(g.over, "nobody can move any more");
        assert_eq!(deltas(&g).iter().sum::<i64>(), 0);
    }

    #[test]
    fn sam_pays_per_card() {
        let mut g = game_of(Sam, &["3s 9h", "4s 5s 2h", "6s 7s"], Some(0));
        assert!(g.play(0, cards("3s")).is_err(), "declarations first");
        for i in 0..3 {
            g.declare(i, false).unwrap();
        }
        assert!(g.declare(0, true).is_err());
        g.play(0, cards("3s")).unwrap();
        g.play(1, cards("4s")).unwrap();
        g.pass(2).unwrap();
        let ev = g.play(0, cards("9h")).unwrap();
        assert!(ev.contains(&Event::Cong { player: 2 }));
        assert!(g.over);
        // player 1: two cards + 5 for the two; player 2 never played: 15
        assert_eq!(deltas(&g), [220, -70, -150]);
        assert_eq!(places(&g), [1, 3, 3]);
    }

    #[test]
    fn sam_declaration() {
        let mut g = game_of(Sam, &["3s 9h", "4s 4h 2h", "6s 7s"], Some(0));
        g.declare(1, true).unwrap();
        assert_eq!(g.turn, 1);
        g.play(1, cards("2h")).unwrap();
        g.pass(2).unwrap();
        g.pass(0).unwrap();
        g.play(1, cards("4s 4h")).unwrap();
        assert_eq!((deltas(&g), places(&g)), (vec![-200, 400, -200], vec![3, 1, 3]));

        let mut g = game_of(Sam, &["3s 9h", "4s 4h 2h", "6s 7s"], Some(0));
        g.declare(1, true).unwrap();
        g.play(1, cards("4s")).unwrap();
        let ev = g.play(2, cards("7s")).unwrap();
        assert_eq!(ev, [Event::DeclarerBeaten { by: 2, player: 1 }]);
        assert_eq!((deltas(&g), places(&g)), (vec![200, -400, 200], vec![2, 3, 1]));
    }

    #[test]
    fn sam_must_guard_against_last_card() {
        let mut g = game_of(Sam, &["3s 9h Kh", "4s", "6s 7s"], Some(0));
        g.declaring = None;
        assert!(g.play(0, cards("3s")).is_err());
        assert!(g.auto().is_empty());
        assert_eq!(g.players[0].hand, cards("3s 9h"), "auto-play had to lead the king");
    }

    #[test]
    fn random_games_terminate_zero_sum() {
        for v in [South, North, Sam] {
            for k in 0..1500 {
                let n = 2 + k % 3;
                let seats: Vec<_> = (0..n).map(|i| (i as i64, i)).collect();
                let (mut g, _) = Game::deal(v, &seats, None, 10);
                let mut steps = 0;
                if g.declaring.is_some() && k % 2 == 0 {
                    g.declare(k % n, true).unwrap();
                }
                while !g.over {
                    if g.declaring.is_some() {
                        g.auto();
                    }
                    let i = g.turn;
                    // Try a random same-rank group before falling back to auto.
                    let c = g.players[i].hand[rand::random_range(0..g.players[i].hand.len())];
                    let group: Vec<_> =
                        g.players[i].hand.iter().copied().filter(|&x| rank(x) == rank(c)).collect();
                    if g.play(i, group).is_err() && g.play(i, vec![c]).is_err() {
                        let was = g.turn;
                        g.auto();
                        assert!(g.over || g.players[g.turn].active(), "{v:?} stuck after {was}");
                    }
                    steps += 1;
                    assert!(steps < 1000);
                }
                assert_eq!(g.players.iter().map(|p| p.delta).sum::<i64>(), 0);
                assert!(g.players.iter().all(|p| p.place.is_some()));
            }
        }
    }
}
