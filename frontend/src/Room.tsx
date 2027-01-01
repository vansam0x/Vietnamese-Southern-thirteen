import { useEffect, useMemo, useState } from "react";
import { Avatar, cardName, Cards, Minis } from "./Cards";
import { Figure, lookFor } from "./Figure";
import { Hand } from "./Hand";
import { MatArt } from "./Mat";
import { PLACES, signed } from "./Lobby";
import { PanelButton, SidePanel } from "./SidePanel";
import { copyInvite, GAMES, isPhom, KINDS, send, useStore, type Board, type Chat, type Kind, type Room, type Seat } from "./store";

// Play runs counter-clockwise, as it does around a real mat.
/** Seats in playing order, starting from the viewer. A fifth one shares the top of the mat. */
const SIDES: Record<number, string[]> = { 4: ["bottom", "right", "top", "left"], 5: ["bottom", "right", "top tr", "top tl", "left"] };

export function RoomView({ room }: { room: Room }) {
  const { me, chat } = useStore();
  const mySeat = room.you_seat;
  const mine = mySeat === null ? null : room.seats[mySeat];
  const playing = !!mine?.in_game && mine.place === null && !mine.cong;
  const declaring = !!room.game && !isPhom(room.game) && room.game.declaring;
  const myTurn = !!room.game && !declaring && room.game.turn === mySeat;
  const isHost = room.host === me?.id && mySeat !== null;
  const side = (seat: number) => SIDES[room.seats.length][(seat - (mySeat ?? 0) + room.seats.length) % room.seats.length];

  useEffect(() => {
    document.title = myTurn ? "Your turn! Thirteen" : `${room.name}, Thirteen`;
    return () => void (document.title = "Thirteen");
  }, [myTurn, room.name]);

  const leave = () => {
    if (!playing || confirm("Leave now? Your hand will be played automatically until the game ends.")) send({ type: "leave" });
  };

  return (
    <div className="shell in-room">
      <header>
        <div className="room-title">
          <h1>{room.name}</h1>
          <p>
            {GAMES[room.kind]}, code <b>{room.code}</b>, stake {room.bet}
            {room.spectators.length > 0 && `, ${room.spectators.length} watching`}
          </p>
        </div>
        <button onClick={() => copyInvite(room.code)}>Copy invite link</button>
        {mySeat !== null && !playing && <button onClick={() => send({ type: "stand" })}>Stand up</button>}
        <PanelButton />
        <button onClick={leave}>Leave</button>
      </header>
      <main className="play mat">
        <MatArt />
        <div className={`table ${room.kneel ? "with-figures" : ""} ${room.seats.length === 5 ? "five" : ""}`}>
          {room.seats.map((s, i) => (
            <div key={i} className={`seat ${side(i)}`}>
              {s ? (
                <SeatView seat={s} index={i} room={room} chat={chat} canKick={isHost && !room.game && s.user.id !== me?.id} />
              ) : (
                <button className="sit" onClick={() => send({ type: "sit", seat: i })}>
                  {mySeat === null ? "Sit here" : "Move here"}
                </button>
              )}
            </div>
          ))}
          <div className="centre">
            <Centre room={room} side={side} isHost={isHost} />
          </div>
        </div>
        {mine?.in_game && room.game ? (
          <Hand room={room} myTurn={myTurn} seat={mine} />
        ) : (
          <p className="watching">
            {mySeat === null
              ? "You are watching. Hands stay hidden until the game ends."
              : room.game
                ? "You join at the next deal."
                : ""}
          </p>
        )}
      </main>
      <SidePanel />
    </div>
  );
}

function SeatView({ seat, index, room, chat, canKick }: { seat: Seat; index: number; room: Room; chat: Chat[]; canKick: boolean }) {
  const game = room.game;
  const shed = game && !isPhom(game) ? game : null;
  const board = game && isPhom(game) ? game.boards.find((b) => b.seat === index) : undefined;
  const turn = !!game && !shed?.declaring && game.turn === index;
  const status = seat.cong
    ? "Burned"
    : seat.place
      ? `Finished ${PLACES[seat.place].toLowerCase()}`
      : !seat.online
        ? "Offline"
        : seat.auto
          ? "Auto-play"
          : shed?.declarer === index
            ? "Declared Sâm"
            : seat.passed
              ? "Passed"
              : room.game && !seat.in_game
                ? "Next deal"
                : room.host === seat.user.id && !room.game
                  ? "Host"
                  : "";
  return (
    <>
      {room.kneel && <Figure seat={seat} look={lookFor(room.seats, index)} />}
      <div className="seat-side">
        <div className={`player ${turn ? "turn" : ""} ${seat.passed || seat.cong || !seat.online ? "dim" : ""}`}>
          <Avatar user={seat.user} />
          <div>
            <b>{seat.user.name}</b>
            <small>{status || `${seat.user.points} points`}</small>
            {room.kneel && <small className="knelt">Knelt {seat.knelt}<span> {seat.knelt === 1 ? "game" : "games"}</span></small>}
          </div>
          {seat.cards > 0 && (
            <span className="card-back" aria-label={`${seat.cards} cards left`}>
              {seat.cards}
            </span>
          )}
          {turn && <Timer room={room} />}
          {canKick && (
            <button className="plain" aria-label={`Remove ${seat.user.name} from the seat`} title="Remove from seat" onClick={() => send({ type: "kick", user_id: seat.user.id })}>
              ✕
            </button>
          )}
        </div>
        {board && <Tray board={board} />}
      </div>
      <Bubble userId={seat.user.id} chat={chat} />
    </>
  );
}

/** What a Phỏm player has on the mat: discards, eaten cards and melds. */
function Tray({ board }: { board: Board }) {
  if (!board.discards.length && !board.eaten.length && !board.melds.length) return null;
  return (
    <div className="tray">
      {board.laid ? board.melds.map((m) => <Minis key={m[0]} cards={m} marked={board.eaten} />) : board.eaten.length > 0 && <Minis cards={board.eaten} marked={board.eaten} />}
      {board.discards.length > 0 && (
        <div className="discards" title="Discards">
          <Minis cards={board.discards} />
        </div>
      )}
    </div>
  );
}

function Timer({ room }: { room: Room }) {
  const g = room.game!;
  const deadline = Math.round((Date.now() + g.turn_left_ms) / 1500);
  return <TimerBar key={`${g.turn}-${deadline}`} left={g.turn_left_ms} total={room.turn_secs * 1000} />;
}

function TimerBar(props: { left: number; total: number }) {
  // Frozen at mount: changing the duration of a running animation makes it jump.
  const [{ left, total }] = useState(props);
  return <span className="timer" style={{ animationDuration: `${left}ms`, ["--from" as string]: Math.min(1, left / total) }} />;
}

/** Latest thing a seated player said, shown for a few seconds. */
function Bubble({ userId, chat }: { userId: number; chat: Chat[] }) {
  const last = chat.findLast((m) => m.from?.id === userId);
  const [, refresh] = useState(0);
  const left = last ? Date.parse(last.at) + 6000 - Date.now() : 0;
  useEffect(() => {
    if (left <= 0) return;
    const t = setTimeout(() => refresh((n) => n + 1), left);
    return () => clearTimeout(t);
  }, [last?.at]);
  return last && left > 0 ? <p className="speech">{last.text}</p> : null;
}

function Centre({ room, side, isHost }: { room: Room; side: (seat: number) => string; isHost: boolean }) {
  const ready = room.seats.filter((s) => s?.online).length;
  const game = room.game;
  if (game && isPhom(game))
    return (
      <div className="stock">
        <div className="deck" aria-label={`${game.stock} cards in the stock`}>
          {game.stock}
        </div>
        {game.offer !== null && <Cards cards={[game.offer]} key={game.offer} />}
      </div>
    );
  if (game?.declaring)
    return (
      <div className="lead declare">
        Anyone declaring Sâm?
        <TimerBar left={game.turn_left_ms} total={10000} />
      </div>
    );
  if (game) {
    const { pile, must_include } = game;
    if (pile.length === 0) {
      const who = room.seats[game.turn]?.user.name;
      return (
        <p className="lead">
          {who} leads{must_include !== null && ` and must play ${cardName(must_include)}`}
        </p>
      );
    }
    return (
      <div className="pile">
        {pile.slice(-3).map((m, i, shown) => (
          <div key={pile.length - shown.length + i} className={`throw from-${side(m.seat)} depth-${shown.length - 1 - i}`} aria-hidden={i < shown.length - 1}>
            <Cards cards={m.cards} />
          </div>
        ))}
      </div>
    );
  }
  return (
    <div className="between">
      {room.result && <Result result={room.result} />}
      {room.next_deal_ms !== null && <Countdown ms={room.next_deal_ms} />}
      <div className="deal-row">
        {isHost && (
          <label className="next-game">
            Game
            <select value={room.kind} onChange={(e) => send({ type: "set_game", game: e.target.value as Kind })}>
              {KINDS.map((k) => (
                <option key={k} value={k}>
                  {GAMES[k]}
                </option>
              ))}
            </select>
          </label>
        )}
        {isHost ? (
          <>
            <button className="primary" disabled={ready < 2} onClick={() => send({ type: "start" })}>
              {room.next_deal_ms !== null ? "Deal now" : room.result ? "Deal again" : "Deal cards"}
            </button>
            {room.next_deal_ms !== null && <button onClick={() => send({ type: "pause" })}>Pause</button>}
            {ready < 2 && <p>You need at least one more player. Copy the invite link above.</p>}
          </>
        ) : (
          room.next_deal_ms === null && <p>{ready < 2 ? "Waiting for more players." : "Waiting for the host to deal."}</p>
        )}
      </div>
    </div>
  );
}

function Countdown({ ms }: { ms: number }) {
  const [now, setNow] = useState(Date.now);
  const end = useMemo(() => Date.now() + ms, [ms]);
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(t);
  }, []);
  return <p className="countdown">Next game in {Math.max(0, Math.ceil((end - now) / 1000))}</p>;
}

function Result({ result }: { result: NonNullable<Room["result"]> }) {
  return (
    <div className="result">
      {result.instant && <p>Won instantly with {result.instant}</p>}
      <ol>
        {result.rows.map((r) => (
          <li key={r.user.id}>
            <span>{r.cong ? "Burned" : r.place === result.rows.length ? "Last" : PLACES[r.place]}</span>
            <b>{r.user.name}</b>
            <span className={r.delta < 0 ? "loss" : "gain"}>{signed(r.delta)}</span>
            {(r.note || r.hand.length > 0) && <small>{r.note} <span className="left-over">{r.hand.map(cardName).join(" ")}</span></small>}
          </li>
        ))}
      </ol>
    </div>
  );
}
