//! What the rooms need from a running game, whichever game it is.

use crate::game::{Event, Game, Player};
use crate::phom::Phom;
use crate::rules::{Card, Variant};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    South,
    North,
    Sam,
    Phom,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::South => "south",
            Kind::North => "north",
            Kind::Sam => "sam",
            Kind::Phom => "phom",
        }
    }
    /// Sam deals ten cards each, so one deck serves five.
    pub fn seats(self) -> usize {
        if self == Kind::Sam { 5 } else { 4 }
    }
}

pub enum Table {
    Shed(Game),
    Phom(Phom),
}

/// A move as sent by a player.
pub enum Action {
    Play(Vec<Card>),
    Pass,
    Draw,
    Eat,
    Declare(bool),
}

type Outcome = Result<Vec<Event>, &'static str>;

impl Table {
    pub fn deal(kind: Kind, seats: &[(i64, usize)], leader: Option<i64>, bet: i64) -> (Table, Vec<Event>) {
        let variant = match kind {
            Kind::South => Variant::South,
            Kind::North => Variant::North,
            Kind::Sam => Variant::Sam,
            Kind::Phom => {
                let (g, events) = Phom::deal(seats, leader, bet);
                return (Table::Phom(g), events);
            }
        };
        let (g, events) = Game::deal(variant, seats, leader, bet);
        (Table::Shed(g), events)
    }

    pub fn players(&self) -> &[Player] {
        match self {
            Table::Shed(g) => &g.players,
            Table::Phom(g) => &g.players,
        }
    }

    /// The player everyone is waiting for.
    pub fn turn(&self) -> &Player {
        match self {
            Table::Shed(g) => &g.players[g.turn],
            Table::Phom(g) => &g.players[g.turn],
        }
    }

    /// Waiting for answers from everybody rather than for one player.
    pub fn declaring(&self) -> bool {
        matches!(self, Table::Shed(g) if g.declaring.is_some())
    }

    pub fn over(&self) -> bool {
        match self {
            Table::Shed(g) => g.over,
            Table::Phom(g) => g.over,
        }
    }

    pub fn instant(&self) -> Option<&'static str> {
        match self {
            Table::Shed(g) => g.instant,
            Table::Phom(g) => g.instant,
        }
    }

    pub fn act(&mut self, i: usize, action: Action) -> Outcome {
        match (self, action) {
            (Table::Shed(g), Action::Play(cards)) => g.play(i, cards),
            (Table::Shed(g), Action::Pass) => g.pass(i).map(|()| vec![]),
            (Table::Shed(g), Action::Declare(yes)) => g.declare(i, yes),
            (Table::Phom(g), Action::Play(cards)) => g.discard(i, &cards),
            (Table::Phom(g), Action::Draw) => g.draw(i),
            (Table::Phom(g), Action::Eat) => g.eat(i),
            _ => Err("That move does not exist in this game"),
        }
    }

    pub fn auto(&mut self) -> Vec<Event> {
        match self {
            Table::Shed(g) => g.auto(),
            Table::Phom(g) => g.auto(),
        }
    }

    /// Extra line for a player in the result list.
    pub fn note(&self, i: usize) -> Option<String> {
        let Table::Phom(g) = self else { return None };
        if g.instant.is_some() {
            return None;
        }
        Some(match g.score(i) {
            Some(n) => format!("{n} points"),
            None => "No meld".into(),
        })
    }

    /// Public state, plus help for `me` based on their own cards only.
    pub fn view(&self, me: Option<usize>) -> Value {
        match self {
            Table::Shed(g) => json!({
                "turn": g.players[g.turn].seat,
                "must_include": g.must_include,
                "pile": g.pile.iter().map(|m| json!({
                    "seat": g.players[m.player].seat,
                    "cards": m.cards,
                })).collect::<Vec<_>>(),
                "declaring": g.declaring.is_some(),
                "may_declare": me.is_some_and(|i| g.declaring.as_ref().is_some_and(|d| d[i])),
                "declarer": g.declarer.map(|i| g.players[i].seat),
                "options": me.map(|i| g.options(i)).unwrap_or_default(),
            }),
            Table::Phom(g) => json!({
                "turn": g.players[g.turn].seat,
                "drawing": g.drawing,
                "stock": g.stock.len(),
                "offer": g.offer.map(|o| o.0),
                "boards": g.boards.iter().zip(&g.players).map(|(b, p)| json!({
                    "seat": p.seat,
                    "discards": b.discards,
                    "eaten": b.eaten.iter().map(|e| e.0).collect::<Vec<_>>(),
                    "melds": b.melds,
                    "laid": b.laid,
                })).collect::<Vec<_>>(),
                "mine": me.map(|i| {
                    let a = g.arrangement(i);
                    json!({
                        "melds": a.melds,
                        "rest": a.rest,
                        "can_eat": g.can_eat(i),
                        "last_turn": g.last_turn(i),
                        "suggest": g.suggest_discard(i),
                    })
                }),
            }),
        }
    }
}
