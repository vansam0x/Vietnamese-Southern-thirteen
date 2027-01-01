import type { User } from "./store";

const RANKS = ["3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A", "2"];
const SUITS = ["♠", "♣", "♦", "♥"];
const SUIT_NAMES = ["spades", "clubs", "diamonds", "hearts"];

export const cardName = (c: number) => RANKS[c >> 2] + SUITS[c & 3] + "\uFE0E";
const spoken = (c: number) => `${RANKS[c >> 2]} of ${SUIT_NAMES[c & 3]}`;

type CardProps = { c: number; onClick?: () => void; selected?: boolean; dim?: boolean; eaten?: boolean };

export function Card({ c, onClick, selected, dim, eaten }: CardProps) {
  // U+FE0E keeps phones from drawing suits as emoji.
  const suit = SUITS[c & 3] + "\uFE0E";
  const face = (
    <>
      <span className="card-index">
        {RANKS[c >> 2]}
        <i>{suit}</i>
      </span>
      <span className="card-pip">{suit}</span>
    </>
  );
  const cls = `card ${(c & 3) > 1 ? "red" : ""} ${dim ? "dim" : ""} ${eaten ? "eaten" : ""}`;
  return onClick ? (
    <button type="button" className={cls} aria-pressed={selected} aria-label={spoken(c)} onClick={onClick}>
      {face}
    </button>
  ) : (
    <span className={cls} role="img" aria-label={spoken(c)}>
      {face}
    </span>
  );
}

export function Cards({ cards }: { cards: number[] }) {
  return (
    <div className="cards">
      {cards.map((c) => (
        <Card key={c} c={c} />
      ))}
    </div>
  );
}

/** Small cards for discards and melds next to a seat. */
export function Minis({ cards, marked = [] }: { cards: number[]; marked?: number[] }) {
  return (
    <span className="minis">
      {cards.map((c) => (
        <span key={c} className={`mini ${(c & 3) > 1 ? "red" : ""} ${marked.includes(c) ? "eaten" : ""}`} role="img" aria-label={spoken(c)}>
          {cardName(c)}
        </span>
      ))}
    </span>
  );
}

const COLORS = ["#b3154a", "#1d5fa8", "#1e6b45", "#8a4b12", "#5c3a8c"];
export function Avatar({ user }: { user: User }) {
  return user.avatar ? (
    <img className="avatar" src={user.avatar} alt="" referrerPolicy="no-referrer" />
  ) : (
    <span className="avatar" style={{ background: COLORS[user.id % COLORS.length] }} aria-hidden>
      {[...user.name][0]?.toUpperCase()}
    </span>
  );
}
