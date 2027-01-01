import { useState, type ReactNode } from "react";
import { GAMES, KINDS, type Kind } from "./store";

const RULES: Record<Kind, ReactNode> = {
  south: (
    <>
      <p>Two to four players get 13 cards each. Be the first to play them all.</p>
      <h2>Card order</h2>
      <p>3 is the lowest rank, then 4 up to K, A, and 2 on top. Equal ranks are decided by suit: ♠ ♣ ♦ ♥, hearts highest.</p>
      <h2>What you can play</h2>
      <p>A single card, a pair, three or four of a kind, a straight of three or more, or three or more consecutive pairs. A 2 never goes into a straight or consecutive pairs.</p>
      <h2>Taking turns</h2>
      <p>In a table's first game, whoever holds the lowest card dealt (usually 3♠) starts and must include it. After that the last winner leads. Beat the table with the same kind and number of cards but a higher top card, or pass. After passing you sit out until the trick ends. The last player to beat the table leads next.</p>
      <h2>Chopping</h2>
      <ul>
        <li>Three consecutive pairs beat a single 2.</li>
        <li>Four of a kind beats a single 2, a pair of 2s, and three consecutive pairs.</li>
        <li>Four consecutive pairs beat all of those and four of a kind, even if you have already passed.</li>
      </ul>
      <p>The chopped player pays 1 stake for a black 2, 2 for a red 2, 3 for three consecutive pairs, 4 for four of a kind, 5 for four or more consecutive pairs. If a chop is chopped again, the last victim pays for the whole chain.</p>
      <h2>Winning instantly</h2>
      <p>A dragon straight (3 to A), four 2s, five consecutive pairs or any six pairs win as soon as they are dealt. Everyone else pays 4 stakes.</p>
      <h2>Scoring</h2>
      <p>With four players, first to last get +2, +1, −1 and −2 stakes. With three: +2, 0, −2. With two: +1, −1. Anyone who has not played a card when the first player goes out is burned and pays the winner 3 stakes. 2s, four of a kind and consecutive pairs still in hand at the end are paid to the winner at chop value.</p>
    </>
  ),
  north: (
    <>
      <p>Like the Southern game, with stricter suits and a trap at the end: you may not go out on a 2.</p>
      <h2>What you can play</h2>
      <p>A single card, a pair of one colour (two red or two black), three or four of a kind, or a straight of three or more in a single suit. There are no consecutive pairs, and no 2 in a straight.</p>
      <h2>Beating the table</h2>
      <p>Singles and straights must be answered in the same suit, pairs in the same colour, always with a higher rank. A 2 answers any lower single, and a pair of 2s any lower pair.</p>
      <h2>Chopping</h2>
      <p>Only four of a kind chops. It beats a single 2, a pair of 2s and a lower four of a kind, for the same payments as in the South.</p>
      <h2>Going out</h2>
      <p>Your last play may not contain a 2 or be four of a kind. Whoever is left with a single 2 can no longer move and waits for the end.</p>
      <h2>Scoring</h2>
      <p>Places pay as in the South. Cards left in hand cost their chop value if they are 2s or four of a kind. Nobody is burned and there are no instant wins.</p>
    </>
  ),
  sam: (
    <>
      <p>Two to five players get 10 cards each. The first one out takes everything, and suits never matter.</p>
      <h2>What you can play</h2>
      <p>A single card, a pair, three or four of a kind, or a straight of three or more in any suits. Straights may start low (A 2 3, 2 3 4) and end with Q K A, but K A 2 is not allowed. Equal ranks do not beat each other.</p>
      <h2>Declaring Sâm</h2>
      <p>Before the first card everyone has 10 seconds to declare. The first to do so leads and must play all ten cards without anyone beating a single play. Success collects 20 stakes from each opponent. If anyone beats a play, the game ends and the declarer pays 20 stakes to each of them.</p>
      <h2>Chopping</h2>
      <p>Four of a kind beats a single 2 (15 stakes) or a lower four of a kind (10 stakes). It does not beat a pair of 2s.</p>
      <h2>One card left</h2>
      <p>When the next player has one card left, any single you play must be your highest.</p>
      <h2>Winning instantly</h2>
      <p>A ten-card straight, four 2s, five pairs or ten cards of one colour collect 20 stakes from everyone.</p>
      <h2>Scoring</h2>
      <p>Losers pay the winner 1 stake per card left, or 15 if they never played a card. Each 2 in hand costs 5 more, each four of a kind 10 more. Places follow the number of cards left. Going out on a 2 is allowed.</p>
    </>
  ),
  phom: (
    <>
      <p>Build melds and keep your loose cards low. Two to four players get 9 cards, the first player 10.</p>
      <h2>Melds</h2>
      <p>Three or four of a kind, or three or more cards in sequence in one suit. The ace is low, so Q K A is not a meld.</p>
      <h2>Your turn</h2>
      <p>Draw from the stock, or eat the previous player's discard if it completes a meld with cards in your hand. Then discard one card. Each meld can hold one eaten card, and a meld with an eaten card cannot be broken up. Everyone has four turns.</p>
      <h2>Laying down</h2>
      <p>With your fourth discard your melds go down in the arrangement with the fewest points. If you have a meld, loose cards that fit melds already on the mat are added to them for you.</p>
      <h2>Winning instantly</h2>
      <p>Nine cards in melds win on the spot and collect 5 stakes from everyone. So does a dealt hand with no two cards of the same rank and none of the same suit within two steps. If one player fed the winner three cards, they pay for the whole table.</p>
      <h2>Scoring</h2>
      <p>Loose cards count A 1, number cards their value, J 11, Q 12, K 13. Lowest wins, and on a tie whoever laid down first. Second, third and last pay the winner 1, 2 and 3 stakes. Without a meld you are burned: you rank behind everyone with one and pay 4.</p>
      <p>Eating is paid right away by whoever discarded the card: 1, 2 and 3 stakes for your first, second and third card, and 4 for one eaten on your last turn.</p>
      <p>We play without the extra turn some tables give after a last-round card is eaten.</p>
    </>
  ),
};

export function Rules() {
  const [kind, setKind] = useState<Kind>("south");
  return (
    <section className="rules">
      <h1>Rules at these tables</h1>
      <div className="rule-tabs">
        {KINDS.map((k) => (
          <button key={k} className="plain" aria-current={k === kind || undefined} onClick={() => setKind(k)}>
            {GAMES[k]}
          </button>
        ))}
      </div>
      {RULES[kind]}
      <h2>Kneeling tables</h2>
      <p>Everyone starts sitting cross-legged on the mat. Whoever finishes last goes down on their knees, and may only sit again after finishing first. Burned players kneel too, and after an instant win so does everyone but the winner. Giving up your seat does not help: the table remembers until it closes. Each seat shows how many games that player has knelt: the game they lost, plus every game after it that did not get them back up.</p>
      <p>Points are only for the leaderboard and have no money value.</p>
    </section>
  );
}
