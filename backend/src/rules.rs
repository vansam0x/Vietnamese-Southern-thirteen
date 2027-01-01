//! Combination detection and beating/chopping rules of the shedding games:
//! Tien Len (Southern and Northern) and Sam Loc.
//!
//! A card is a number 0..52: `rank = c / 4` (0 = 3, ..., 11 = A, 12 = 2),
//! `suit = c % 4` (0 ♠, 1 ♣, 2 ♦, 3 ♥). Comparing cards is comparing numbers.

pub type Card = u8;
pub const TWO: u8 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    South,
    /// Strict suits: answers must match suit (singles, straights) or colour (pairs).
    North,
    /// Ten cards, suits never matter, first one out takes all.
    Sam,
}
use Variant::*;

pub fn card_name(c: Card) -> String {
    const RANKS: [&str; 13] = ["3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A", "2"];
    format!("{}{}", RANKS[rank(c) as usize], ["♠", "♣", "♦", "♥"][c as usize % 4])
}

pub fn rank(c: Card) -> u8 {
    c / 4
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Single,
    Pair,
    Triple,
    Quad,
    Straight,
    /// Three or more consecutive pairs ("doi thong").
    PairRun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    pub kind: Kind,
    /// Number of cards.
    pub len: usize,
    /// Highest card.
    pub top: Card,
}

/// `cards` must be sorted ascending without duplicates.
pub fn classify(cards: &[Card], v: Variant) -> Option<Combo> {
    let n = cards.len();
    let top = *cards.last()?;
    let same = cards.iter().all(|&c| rank(c) == rank(top));
    let kind = match n {
        1 => Kind::Single,
        2 if same && (v != North || red(cards[0]) == red(cards[1])) => Kind::Pair,
        3 if same => Kind::Triple,
        4 if same => Kind::Quad,
        _ if n >= 3
            && rank(top) != TWO
            && cards.windows(2).all(|w| rank(w[1]) == rank(w[0]) + 1)
            && (v != North || cards.iter().all(|&c| c % 4 == top % 4)) =>
        {
            Kind::Straight
        }
        _ if n >= 3 && v == Sam && rank(top) == TWO => return low_straight(cards),
        _ if v == South
            && n >= 6
            && n % 2 == 0
            && rank(top) != TWO
            && cards.chunks(2).all(|p| rank(p[0]) == rank(p[1]))
            && cards.chunks(2).zip(cards.chunks(2).skip(1)).all(|(a, b)| rank(b[0]) == rank(a[0]) + 1) =>
        {
            Kind::PairRun
        }
        _ => return None,
    };
    Some(Combo { kind, len: n, top })
}

fn red(c: Card) -> bool {
    c % 4 >= 2
}

/// Sam only: A-2-3, 2-3-4-5 and so on, where ace and two count low.
fn low_straight(cards: &[Card]) -> Option<Combo> {
    let low = |c: Card| (rank(c) + 2) % 13;
    let mut sorted = cards.to_vec();
    sorted.sort_unstable_by_key(|&c| low(c));
    let run = low(sorted[0]) <= 1 && sorted.windows(2).all(|w| low(w[1]) == low(w[0]) + 1);
    // The top card is a 3 or higher, so low straights compare correctly with the rest.
    run.then(|| Combo { kind: Kind::Straight, len: cards.len(), top: sorted[sorted.len() - 1] })
}

impl Combo {
    /// Four of a kind or a pair run.
    pub fn is_bomb(&self) -> bool {
        matches!(self.kind, Kind::Quad | Kind::PairRun)
    }

    fn is_twos(&self, kind: Kind) -> bool {
        self.kind == kind && rank(self.top) == TWO
    }

    pub fn beats(&self, other: &Combo, v: Variant) -> bool {
        if self.kind == other.kind && self.len == other.len {
            let higher = rank(self.top) > rank(other.top);
            return match v {
                South => self.top > other.top,
                Sam => higher,
                // Twos answer any suit or colour.
                North if rank(self.top) == TWO => self.top > other.top,
                North => match self.kind {
                    Kind::Single | Kind::Straight => higher && self.top % 4 == other.top % 4,
                    Kind::Pair => higher && red(self.top) == red(other.top),
                    _ => higher,
                },
            };
        }
        let single_two = other.is_twos(Kind::Single);
        let pair_two = other.is_twos(Kind::Pair);
        match (v, self.kind) {
            (Sam, Kind::Quad) => single_two,
            (North, Kind::Quad) => single_two || pair_two,
            (South, Kind::PairRun) if self.len == 6 => single_two,
            (South, Kind::Quad) => single_two || pair_two || (other.kind == Kind::PairRun && other.len == 6),
            (South, Kind::PairRun) => {
                single_two
                    || pair_two
                    || other.kind == Kind::Quad
                    || (other.kind == Kind::PairRun && other.len < self.len)
            }
            _ => false,
        }
    }
}

/// What a combination costs its owner when chopped, in multiples of the stake.
pub fn chop_value(cards: &[Card], combo: &Combo, v: Variant) -> i64 {
    match combo.kind {
        Kind::Quad if v == Sam => 10,
        _ if v == Sam => 15,
        Kind::PairRun if combo.len == 6 => 3,
        Kind::Quad => 4,
        Kind::PairRun => 5,
        _ => cards.iter().map(|&c| two_value(c)).sum(),
    }
}

/// Black two 1, red two 2, anything else 0.
fn two_value(c: Card) -> i64 {
    match (rank(c) == TWO, c % 4) {
        (false, _) => 0,
        (true, 0 | 1) => 1,
        _ => 2,
    }
}

fn counts(hand: &[Card]) -> [usize; 13] {
    let mut k = [0; 13];
    for &c in hand {
        k[rank(c) as usize] += 1;
    }
    k
}

/// Penalty ("thoi") for twos, quads and pair runs still in hand at the end.
pub fn stuck_value(hand: &[Card], v: Variant) -> i64 {
    let k = counts(hand);
    if v == Sam {
        return 5 * k[12] as i64 + 10 * k.iter().filter(|&&n| n == 4).count() as i64;
    }
    let mut total: i64 = hand.iter().map(|&c| two_value(c)).sum();
    let mut run = 0;
    for r in 0..=12 {
        // The r = 12 (twos) iteration only closes the last pair run.
        if r < 12 && k[r] == 4 {
            total += 4;
        }
        if v == South && r < 12 && (k[r] == 2 || k[r] == 3) {
            run += 1;
        } else {
            total += match run {
                0..=2 => 0,
                3 => 3,
                _ => 5,
            };
            run = 0;
        }
    }
    total
}

/// Does the hand hold a run of four or more pairs that beats `target`?
pub fn has_long_run_beating(hand: &[Card], target: &Combo) -> bool {
    let k = counts(hand);
    for start in 0..12usize {
        let mut pairs: Vec<Card> = vec![];
        for r in start..12 {
            if k[r] < 2 {
                break;
            }
            // The two highest cards of each rank.
            let mut of_rank: Vec<Card> = hand.iter().copied().filter(|&c| rank(c) as usize == r).collect();
            of_rank.sort_unstable();
            pairs.extend(&of_rank[of_rank.len() - 2..]);
            if pairs.len() >= 8 && classify(&pairs, South).is_some_and(|c| c.beats(target, South)) {
                return true;
            }
        }
    }
    false
}

/// Combinations from `hand` that contain `c` and could answer a play of `len` cards:
/// same-rank groups, straights of that length and every pair run. Where several cards
/// fit, the lowest is used, except at the top, where each one is tried.
pub fn candidates(hand: &[Card], c: Card, len: usize, v: Variant) -> Vec<Vec<Card>> {
    let of = |r: u8| -> Vec<Card> { hand.iter().copied().filter(|&x| rank(x) == r).collect() };
    let mut out = vec![];
    let same = of(rank(c));
    for mask in 1u32..1 << same.len() {
        let pick: Vec<Card> = (0..same.len()).filter(|b| mask >> b & 1 == 1).map(|b| same[b]).collect();
        if pick.contains(&c) && (pick.len() == len || pick.len() == 4) {
            out.push(pick);
        }
    }
    // Positions run A 2 3 ... K A; only Sam uses the low end.
    let at = |p: u8| (p + 11) % 13;
    let first = if v == Sam { 0 } else { 2 };
    let mut runs = |width: usize, each: usize| {
        for start in first..(15 - width as u8).max(first) {
            let ranks: Vec<u8> = (0..width as u8).map(|k| at(start + k)).collect();
            if !ranks.contains(&rank(c)) {
                continue;
            }
            let usable = |r: u8| -> Vec<Card> {
                of(r).into_iter().filter(|x| v != North || x % 4 == c % 4).collect()
            };
            let pick = |r: u8, seed: Option<Card>| -> Option<Vec<Card>> {
                let mut cards: Vec<Card> = seed.into_iter().collect();
                if r == rank(c) && !cards.contains(&c) {
                    cards.push(c);
                }
                let free: Vec<Card> = usable(r).into_iter().filter(|x| !cards.contains(x)).collect();
                cards.extend(free.iter().take(each.saturating_sub(cards.len())));
                (cards.len() == each).then_some(cards)
            };
            let Some(body) = ranks[..width - 1].iter().map(|&r| pick(r, None)).collect::<Option<Vec<_>>>() else {
                continue;
            };
            for top in usable(ranks[width - 1]) {
                if let Some(end) = pick(ranks[width - 1], Some(top)) {
                    let mut cards: Vec<Card> = body.iter().flatten().copied().chain(end).collect();
                    cards.sort_unstable();
                    out.push(cards);
                }
            }
        }
    };
    if len >= 3 {
        runs(len, 1);
    }
    if v == South {
        for pairs in 3..=6 {
            runs(pairs, 2);
        }
    }
    out
}

/// Hands that win as soon as they are dealt ("toi trang").
pub fn instant_win(hand: &[Card], v: Variant) -> Option<&'static str> {
    if v == North || (v == Sam && hand.len() != 10) {
        return None;
    }
    let k = counts(hand);
    if k[12] == 4 {
        return Some("four twos");
    }
    if v == Sam {
        return if classify(hand, Sam).is_some_and(|c| c.kind == Kind::Straight) {
            Some("a dragon straight")
        } else if k.iter().map(|n| n / 2).sum::<usize>() == 5 {
            Some("five pairs")
        } else if hand.iter().all(|&c| red(c) == red(hand[0])) {
            Some("ten cards of one colour")
        } else {
            None
        };
    }
    if k[..12].iter().all(|&n| n >= 1) {
        return Some("a dragon straight");
    }
    let mut run = 0;
    for &n in &k[..12] {
        run = if n >= 2 { run + 1 } else { 0 };
        if run == 5 {
            return Some("five consecutive pairs");
        }
    }
    // Four of a kind counts as two pairs.
    (k.iter().map(|n| n / 2).sum::<usize>() == 6).then_some("six pairs")
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// "3s 10h 2d" -> sorted cards.
    pub fn cards(s: &str) -> Vec<Card> {
        let mut v: Vec<Card> = s
            .split_whitespace()
            .map(|t| {
                let (r, s) = t.split_at(t.len() - 1);
                let r = ["3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A", "2"]
                    .iter()
                    .position(|x| *x == r)
                    .unwrap();
                (r * 4 + "scdh".find(s).unwrap()) as u8
            })
            .collect();
        v.sort_unstable();
        v
    }
    fn beats_in(a: &str, b: &str, v: Variant) -> bool {
        classify(&cards(a), v).unwrap().beats(&classify(&cards(b), v).unwrap(), v)
    }
    fn beats(a: &str, b: &str) -> bool {
        beats_in(a, b, South)
    }
    const RUN3: &str = "3s 3c 4s 4c 5s 5c";
    const RUN4: &str = "3s 3c 4s 4c 5s 5c 6s 6c";

    #[test]
    fn classification() {
        let kind = |s: &str| classify(&cards(s), South).map(|c| c.kind);
        assert_eq!(kind("3s"), Some(Kind::Single));
        assert_eq!(kind("3s 3h"), Some(Kind::Pair));
        assert_eq!(kind("3s 4h"), None);
        assert_eq!(kind("2s 2h 2c"), Some(Kind::Triple));
        assert_eq!(kind("9s 9h 9c 9d"), Some(Kind::Quad));
        assert_eq!(kind("Qs Kh Ac"), Some(Kind::Straight));
        assert_eq!(kind("Ks Ah 2c"), None, "no twos in straights");
        assert_eq!(kind("3s 4h 6c"), None);
        assert_eq!(kind(RUN3), Some(Kind::PairRun));
        assert_eq!(kind("3s 3c 4s 4c"), None, "two pairs are not a run");
        assert_eq!(kind("Ks Kc As Ac 2s 2c"), None);
        assert_eq!(kind("3s 3c 4s 4c 6s 6c"), None);
        assert_eq!(classify(&[], South), None);
    }

    #[test]
    fn same_kind() {
        assert!(beats("3c", "3s"));
        assert!(beats("2s", "Ah"));
        assert!(beats("8h 8s", "8c 8d"));
        assert!(!beats("8c 8d", "8h 8s"));
        assert!(beats("4s 5s 6h", "4h 5h 6d"));
        assert!(!beats("4s 5s 6h 7h", "3s 4h 5h"), "straights must match in length");
        assert!(!beats("4s 4c 4d", "3s 3c"));
    }

    #[test]
    fn chops() {
        assert!(beats(RUN3, "2h"));
        assert!(!beats(RUN3, "2h 2s"));
        assert!(!beats(RUN3, "Ah"));
        assert!(beats("3s 3c 3d 3h", "2h"));
        assert!(beats("3s 3c 3d 3h", "2h 2s"));
        assert!(!beats("3s 3c 3d 3h", "2h 2s 2c"));
        assert!(beats("3s 3c 3d 3h", RUN3));
        assert!(!beats("9s 9c 9d 9h", RUN4));
        assert!(beats(RUN4, "9s 9c 9d 9h"));
        assert!(beats(RUN4, "2h 2s"));
        assert!(beats(RUN4, "7s 7c 8s 8c 9s 9c"));
        assert!(!beats(RUN4, "Ah Ac"));
    }

    #[test]
    fn instant_wins() {
        assert_eq!(instant_win(&cards("3s 4s 5s 6s 7s 8s 9s 10s Js Qs Ks As 2s"), South), Some("a dragon straight"));
        assert_eq!(instant_win(&cards("2s 2c 2d 2h 4s 5s 6s 8s 9s 10s Js Qs Ks"), South), Some("four twos"));
        assert_eq!(instant_win(&cards("3s 3c 4s 4c 5s 5c 6s 6c 7s 7c 9s Js Ks"), South), Some("five consecutive pairs"));
        assert_eq!(instant_win(&cards("3s 3c 4s 4c 6s 6c 8s 8c 9s 9c Js Jc Ks"), South), Some("six pairs"));
        assert_eq!(instant_win(&cards("3s 3c 4s 4c 6s 6c 8s 8c 9s 9c Js Qc Ks"), South), None);
    }

    #[test]
    fn stuck() {
        assert_eq!(stuck_value(&cards("3s 2s 2h"), South), 3);
        assert_eq!(stuck_value(&cards("9s 9c 9d 9h 4s"), South), 4);
        assert_eq!(stuck_value(&cards("Qs Qc Ks Kc As Ac"), South), 3);
        assert_eq!(stuck_value(&cards(RUN4), South), 5);
        assert_eq!(stuck_value(&cards("3s 4s 5s"), South), 0);
    }

    #[test]
    fn long_runs() {
        let two = classify(&cards("2h"), South).unwrap();
        assert!(has_long_run_beating(&cards(RUN4), &two));
        assert!(!has_long_run_beating(&cards(RUN3), &two));
        assert!(!has_long_run_beating(&cards(RUN4), &classify(&cards("Ah"), South).unwrap()));
    }

    #[test]
    fn northern_suits() {
        let ok = |s: &str| classify(&cards(s), North).is_some();
        assert!(ok("6d 6h") && ok("6s 6c") && !ok("6s 6h"), "pairs share a colour");
        assert!(ok("3h 4h 5h") && !ok("3h 4h 5d"), "straights share a suit");
        assert!(!ok("3s 3c 4s 4c 5s 5c"), "no consecutive pairs");
        let b = |x: &str, y: &str| beats_in(x, y, North);
        assert!(b("7d", "6d") && !b("7h", "6d"));
        assert!(b("2s", "Ah") && b("2h", "2s") && !b("2s", "2h"));
        assert!(b("7d 7h", "6d 6h") && !b("7s 7c", "6d 6h"));
        assert!(b("2s 2c", "Ad Ah") && b("2d 2h", "2s 2c"));
        assert!(b("4h 5h 6h", "3h 4h 5h") && !b("4s 5s 6s", "3h 4h 5h"));
        assert!(b("3s 3c 3d 3h", "2h") && b("3s 3c 3d 3h", "2d 2h") && !b("3s 3c 3d 3h", "Ah"));
    }

    #[test]
    fn sam_ranks() {
        let b = |x: &str, y: &str| beats_in(x, y, Sam);
        assert!(!b("7h", "7s") && b("8s", "7h"));
        assert!(b("2s 3s 4h", "As 2d 3c"), "low straights");
        assert!(b("3s 4s 5h", "2s 3d 4c") && b("Qs Kh As", "10s Jh Qs"));
        assert!(classify(&cards("Ks As 2s"), Sam).is_none());
        assert!(classify(&cards("Qs Ks As 2s 3s"), Sam).is_none(), "no wrapping around");
        assert!(classify(&cards("As 2s 3h 4h 5s 6s 7s 8s 9s 10s"), Sam).is_some());
        assert!(b("3s 3c 3d 3h", "2h") && !b("3s 3c 3d 3h", "2d 2h"));
        assert!(!b("3s 3c", "2h"));
        assert_eq!(instant_win(&cards("3s 4s 5h 6s 7s 8s 9s 10s Js Qd"), Sam), Some("a dragon straight"));
        assert_eq!(instant_win(&cards("3s 3h 5h 5s 7s 7d 9s 9h Js Jd"), Sam), Some("five pairs"));
        assert_eq!(instant_win(&cards("3s 3c 5c 5s 7s 8c 9s Ks Js Qs"), Sam), Some("ten cards of one colour"));
        assert_eq!(stuck_value(&cards("2s 2h 4s 4h 4d 4c"), Sam), 20);
    }
}
