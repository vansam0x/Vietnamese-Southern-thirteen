import { useEffect, useState } from "react";
import { Card, cardName } from "./Cards";
import { isPhom, send, type PhomGame, type Room, type Seat, type ShedGame } from "./store";

type Props = { room: Room; myTurn: boolean; seat: Seat };

export function Hand(props: Props) {
  const { room, myTurn, seat } = props;
  const game = room.game!;
  return (
    <section className={`hand ${myTurn ? "active" : ""}`} aria-label="Your hand">
      {seat.auto ? (
        <>
          <div className="hand-actions">
            <p>You were away, so your turns are played automatically.</p>
            <button className="primary" onClick={() => send({ type: "back" })}>
              I'm back
            </button>
          </div>
          <Fan groups={[room.hand]} />
        </>
      ) : isPhom(game) ? (
        <PhomHand {...props} game={game} />
      ) : (
        <ShedHand {...props} game={game} />
      )}
    </section>
  );
}

function Fan({ groups, picked = [], dim, eaten, onPick }: { groups: number[][]; picked?: number[]; dim?: (c: number) => boolean; eaten?: number[]; onPick?: (c: number) => void }) {
  return (
    <div className="fan">
      {groups.map((cards, g) =>
        cards.map((c, i) => (
          <div key={c} className={`slot ${g > 0 && i === 0 ? "gap" : ""}`}>
            <Card c={c} selected={picked.includes(c)} dim={dim?.(c)} eaten={eaten?.includes(c)} onClick={() => onPick?.(c)} />
          </div>
        )),
      )}
    </div>
  );
}

const same = (a: number[], b: number[]) => a.length === b.length && a.every((c) => b.includes(c));

function ShedHand({ room, myTurn, seat, game }: Props & { game: ShedGame }) {
  const [picked, setPicked] = useState<number[]>([]);
  const [smart, setSmart] = useState(() => localStorage.getItem("smart-pick") !== "off");
  const leading = game.pile.length === 0;
  const plays = game.options.map(([, cards]) => cards).filter((p, i, all) => all.findIndex((q) => same(p, q)) === i);
  // Cards already played drop out of the selection on their own.
  const selection = picked.filter((c) => room.hand.includes(c));
  const isPlay = plays.some((p) => same(p, selection));
  const out = seat.place !== null || seat.cong;
  const assist = smart && !leading;

  const table = game.pile.at(-1)?.cards.join();
  useEffect(() => {
    // The table changed: a selection that no longer answers it is only in the way.
    if (assist && !isPlay) setPicked([]);
  }, [table]);

  const pick = (c: number) => {
    if (assist) {
      const play = game.options.find(([k]) => k === c)?.[1];
      if (!play) return;
      if (!selection.length || isPlay) return setPicked(selection.includes(c) ? [] : play);
    }
    setPicked(selection.includes(c) ? selection.filter((x) => x !== c) : [...selection, c]);
  };
  const hint = () => setPicked(plays[(plays.findIndex((p) => same(p, selection)) + 1) % plays.length]);
  const toggleSmart = () => {
    localStorage.setItem("smart-pick", smart ? "off" : "on");
    setSmart(!smart);
  };

  const message = out
    ? seat.cong
      ? "Burned: someone went out before you played a card."
      : "You are out. Watch the others finish."
    : !myTurn
      ? ""
      : leading
        ? "Your lead, play anything."
        : plays.length === 0
          ? "Nothing in your hand beats this."
          : seat.passed
            ? "You passed, but four consecutive pairs can still chop."
            : "";

  return (
    <>
      <div className="hand-actions">
        {game.declaring ? (
          game.may_declare ? (
            <>
              <p>Will you play every card without being stopped?</p>
              <button onClick={() => send({ type: "declare", yes: false })}>No</button>
              <button className="primary" onClick={() => send({ type: "declare", yes: true })}>
                Declare Sâm
              </button>
            </>
          ) : (
            <p>Waiting for the others to answer.</p>
          )
        ) : (
          <>
            <p>{message}</p>
            {!out && (
              <>
                <label className="smart" title="One click picks the whole pair, straight or other combination that beats the table">
                  <input type="checkbox" checked={smart} onChange={toggleSmart} />
                  Smart pick
                </label>
                <button disabled={!myTurn || !plays.length} onClick={hint}>
                  Hint
                </button>
                <button disabled={!myTurn || leading} className={myTurn && !leading && !plays.length ? "primary" : ""} onClick={() => send({ type: "pass" })}>
                  Pass
                </button>
                <button className="primary" disabled={!myTurn || !selection.length} onClick={() => send({ type: "play", cards: selection })}>
                  Play
                </button>
              </>
            )}
          </>
        )}
      </div>
      <Fan groups={[room.hand]} picked={selection} onPick={pick} dim={(c) => assist && myTurn && !game.options.some(([k]) => k === c)} />
    </>
  );
}

function PhomHand({ room, myTurn, game }: Props & { game: PhomGame }) {
  const [picked, setPicked] = useState<number | null>(null);
  const board = game.boards.find((b) => b.seat === room.you_seat);
  const mine = game.mine;
  if (!mine || !board) return null;
  const choice = picked !== null && room.hand.includes(picked) ? picked : null;
  const message = board.laid
    ? "Your hand is down. Loose cards count against you."
    : !myTurn
      ? ""
      : game.drawing
        ? mine.can_eat
          ? `${cardName(game.offer!)} completes a meld.`
          : "Your turn, draw a card."
        : mine.last_turn
          ? "Last discard. Your melds go down with it."
          : "Discard one card.";
  return (
    <>
      <div className="hand-actions">
        <p>{message}</p>
        {board.laid ? null : myTurn && game.drawing ? (
          <>
            <button className={mine.can_eat ? "" : "primary"} onClick={() => send({ type: "draw" })}>
              Draw
            </button>
            {mine.can_eat && (
              <button className="primary" onClick={() => send({ type: "eat" })}>
                Eat {cardName(game.offer!)}
              </button>
            )}
          </>
        ) : (
          <>
            <button disabled={!myTurn || mine.suggest === null} onClick={() => setPicked(mine.suggest)}>
              Hint
            </button>
            <button className="primary" disabled={!myTurn || choice === null} onClick={() => send({ type: "play", cards: [choice] })}>
              Discard
            </button>
          </>
        )}
      </div>
      {/* Melds first, loose cards after, so nobody has to sort by hand. */}
      <Fan
        groups={board.laid ? [room.hand] : [...mine.melds, mine.rest].filter((g) => g.length)}
        picked={choice === null ? [] : [choice]}
        eaten={board.laid ? [] : board.eaten}
        onPick={(c) => setPicked(c === choice ? null : c)}
      />
    </>
  );
}
