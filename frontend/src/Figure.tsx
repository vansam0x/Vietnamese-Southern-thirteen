import type { ReactNode } from "react";
import type { Seat } from "./store";

const INK = "#3b2519";
const SKIN = "#f3c59b";
const BLUSH = "#e8917a";
const line = { stroke: INK, strokeWidth: 2.6, strokeLinecap: "round", strokeLinejoin: "round" } as const;

type Look = {
  name: string;
  skin?: string;
  shirt: string;
  trousers: string;
  bareArms?: boolean;
  /** Drawn on the torso, in torso coordinates: 0,0 is the collar, hem at y 46 */
  chest?: ReactNode;
  /** Head pieces around 0,0 with a face radius of about 28 */
  behind?: ReactNode;
  hair: ReactNode;
  face?: ReactNode;
};

const LOOKS: Look[] = [
  {
    name: "veteran",
    shirt: "#6f7d45",
    trousers: "#55603a",
    chest: (
      <g {...line} fill="none">
        <path d="M-10-1L0 11L10-1M0 11V46" />
        <path d="M-20 18h11v9h-11zM9 18h11v9H9z" strokeWidth="1.8" />
      </g>
    ),
    hair: (
      <g {...line}>
        <path d="M-27-7C-27-38 31-38 31-7Z" fill="#7d8a4c" />
        <path d="M-39-3C-26-17 30-17 43-3C28-6-24-6-39-3Z" fill="#6b773f" />
        <path d="M2-28l2.4 4.8 5.3.8-3.8 3.7.9 5.200L2-16l-4.8 2.5.9-5.2-3.8-3.7 5.3-.8z" fill="#d9a520" strokeWidth="1.2" />
      </g>
    ),
    face: <path d="M-5 13Q4 7 13 13" fill="none" {...line} strokeWidth="5" />,
  },
  {
    name: "grandma",
    shirt: "#8a5a36",
    trousers: "#2e2a2b",
    chest: (
      <g {...line} fill="none">
        <path d="M-9-1Q0 9 9-1" fill="#fff6e4" />
        <path d="M0 6V46" />
      </g>
    ),
    behind: (
      <g {...line} fill="#2f2b2e">
        <path d="M-34 8C-40-44 46-44 40 8C40 24 24 34 4 35C-16 34-34 24-34 8Z" />
        <path d="M2 32L-14 47L-3 46L4 36L13 47L22 43Z" />
      </g>
    ),
    hair: <path d="M-27 3C-25-22-8-27 4-37C16-27 33-22 35 3C26-10 14-16 4-19C-6-16-18-10-27 3Z" fill="#2f2b2e" {...line} />,
    face: <path d="M-17 11q-3 3-2 6M25 11q3 3 2 6" fill="none" {...line} strokeWidth="1.5" />,
  },
  {
    name: "uncle in a tank top",
    skin: "#e5ad7c",
    shirt: "#fdfdf8",
    trousers: "#2f6fb0",
    bareArms: true,
    chest: <path d="M-13-5Q-9 14 0 14Q9 14 13-5Z" fill="#e5ad7c" {...line} />,
    hair: <path d="M-28 2C-36-20-24-32-14-33L-10-41L-2-35L8-43L12-34C32-34 40-16 33 2L27-10L18-7L11-16L2-8L-7-15L-15-7L-22-11Z" fill="#2b2320" {...line} />,
    face: <path d="M-4 23h3M4 25h3M11 23h3M-11 19h2M18 19h2" {...line} strokeWidth="1.4" />,
  },
  {
    name: "girl in floral pyjamas",
    shirt: "#ef8fa8",
    trousers: "#ef8fa8",
    chest: (
      <g>
        {[[-16, 12], [-6, 24], [8, 14], [17, 28], [-17, 34], [4, 38]].map(([x, y]) => (
          <g key={x} transform={`translate(${x} ${y})`} fill="#fff">
            <circle cx="-2.6" r="2.4" /><circle cx="2.6" r="2.4" /><circle cy="-2.6" r="2.4" /><circle cy="2.6" r="2.4" />
            <circle r="1.8" fill="#e8b02c" />
          </g>
        ))}
      </g>
    ),
    behind: <path d="M-32-6C-34-42 42-42 40-6C41 16 46 30 40 46Q30 50 26 40H-18Q-24 50-33 45C-38 30-33 16-32-6Z" fill="#3a2320" {...line} />,
    hair: (
      <g {...line}>
        <path d="M-28 4C-34-38 42-38 36 4C31-3 29-10 28-15C18-9 4-9-8-19C-13-9-22-6-28 4Z" fill="#3a2320" />
        <circle cx="25" cy="-22" r="6.5" fill="#f2c230" />
        <circle cx="25" cy="-22" r="2" fill="#d2452f" stroke="none" />
      </g>
    ),
  },
  {
    name: "grandpa",
    skin: "#f0bd94",
    shirt: "#dfe9f4",
    trousers: "#dfe9f4",
    chest: (
      <g fill="none" stroke="#5b83b5" strokeWidth="2.6">
        <path d="M-17 2V44M-9 4V45M9 4V45M17 2V44" />
        <path d="M-10-1L0 11L10-1M0 11V46" {...line} />
      </g>
    ),
    hair: (
      <g {...line} fill="#e9e6df">
        <path d="M-27-9C-37-10-38 8-28 9Z" />
        <path d="M33-9C43-10 44 8 34 9Z" />
      </g>
    ),
    face: (
      <g {...line}>
        <path d="M-10 15C-14 36-3 45 4 46C12 45 22 36 18 15Q4 9-10 15Z" fill="#f5f3ee" />
        <g fill="rgb(255 255 255 / .5)" strokeWidth="2">
          <circle cx="-7" cy="1" r="8.5" />
          <circle cx="15" cy="1" r="8.5" />
          <path d="M1.5 0h5" />
        </g>
      </g>
    ),
  },
  {
    name: "schoolboy",
    shirt: "#ffffff",
    trousers: "#23406e",
    chest: (
      <g {...line} fill="#d3202c">
        <path d="M-13-4Q0 7 13-4L10 4Q0 12-10 4Z" />
        <path d="M-2 8L-11 29L-3 27L1 11L7 28L13 24L4 7Z" />
      </g>
    ),
    hair: <path d="M-30 6C-38-42 46-42 38 6L31 4C31-4 30-9 28-12H-21C-23-8-24-3-23 4Z" fill="#241d1f" {...line} />,
  },
];

/** Everyone keeps their own look; a clash at the table moves to the next free one. */
export function lookFor(seats: (Seat | null)[], index: number): number {
  const taken: number[] = [];
  for (let i = 0; i <= index; i++) {
    const seat = seats[i];
    if (!seat) continue;
    let look = seat.user.id % LOOKS.length;
    while (taken.includes(look)) look = (look + 1) % LOOKS.length;
    taken[i] = look;
  }
  return taken[index];
}

/** A thick outlined stroke: arms and legs. */
function Limb({ d, color, width }: { d: string; color: string; width: number }) {
  return (
    <g fill="none" strokeLinecap="round" strokeLinejoin="round">
      <path d={d} stroke={INK} strokeWidth={width + 5} />
      <path d={d} stroke={color} strokeWidth={width} />
    </g>
  );
}

function Head({ look, sad, x, y }: { look: Look; sad: boolean; x: number; y: number }) {
  const skin = look.skin ?? SKIN;
  return (
    <g transform={`translate(${x} ${y})`}>
      {look.behind}
      <g {...line} fill={skin}>
        <circle cx="-27" cy="4" r="6" />
        <circle cx="33" cy="4" r="6" />
        <path d="M-27-2C-27-34 33-34 33-2C33 20 20 29 3 29S-27 20-27-2Z" />
      </g>
      <g fill={BLUSH} opacity="0.6">
        <ellipse cx="-15" cy="11" rx="5.5" ry="3.5" />
        <ellipse cx="22" cy="11" rx="5.5" ry="3.5" />
      </g>
      {look.face}
      {look.hair}
      {sad ? (
        <g {...line} fill="none">
          <path d="M-14-8L-3-12M22-8L11-12" />
          <path d="M-12-2L-4 2L-12 6M20-2L12 2L20 6" />
          <path d="M-4 21Q4 11 12 21Q4 25-4 21Z" fill="#8c2a25" />
          <g className="tears" fill="#7cc4ec" stroke="#3d86b5" strokeWidth="1.5">
            <path d="M-15 8q-5 8 0 11 5-3 0-11z" />
            <path d="M23 8q-5 8 0 11 5-3 0-11z" />
          </g>
        </g>
      ) : (
        <g {...line} fill="none">
          <path d="M-13-9Q-8-13-2-9M10-11Q16-16 21-11" />
          <circle cx="-7" cy="1" r="3.2" fill={INK} stroke="none" />
          <circle cx="15" cy="1" r="3.2" fill={INK} stroke="none" />
          <circle cx="-6" cy="0" r="1.1" fill="#fff" stroke="none" />
          <circle cx="16" cy="0" r="1.1" fill="#fff" stroke="none" />
          <path d="M-5 15Q4 26 14 14Q4 18-5 15Z" fill="#8c2a25" />
        </g>
      )}
    </g>
  );
}

function Sitting({ look }: { look: Look }) {
  const skin = look.skin ?? SKIN;
  const sleeve = look.bareArms ? skin : look.shirt;
  return (
    <>
      <path d="M44 124C10 130 8 154 34 153H106C132 154 130 130 96 124Z" fill={look.trousers} {...line} />
      <path d="M34 140Q58 138 76 150M106 140Q88 139 76 145" fill="none" {...line} />
      <g fill={skin} {...line}>
        <path d="M70 153Q72 143 86 145Q98 148 94 153Z" />
        <path d="M70 153Q66 143 54 145Q42 148 46 153Z" />
      </g>
      <path d="M48 92Q70 82 92 92Q100 112 97 133Q70 142 43 133Q40 112 48 92Z" fill={look.shirt} {...line} />
      <g transform="translate(70 89)">{look.chest}</g>
      <Limb d="M49 98Q32 114 46 127" color={sleeve} width={11} />
      <circle cx="48" cy="129" r="7" fill={skin} {...line} />
      {/* A hand of cards, held close */}
      <g {...line} strokeWidth="1.8" fill="#fff" transform="translate(101 117)">
        {[-38, -14, 10, 34].map((a) => (
          <rect key={a} x="-7" y="-29" width="14" height="22" rx="2" transform={`rotate(${a})`} fill={a === 10 ? "#fff" : "#fbf3e2"} />
        ))}
      </g>
      <Limb d="M91 98Q106 108 101 117" color={sleeve} width={11} />
      <circle cx="101" cy="118" r="7" fill={skin} {...line} />
      <Head look={look} sad={false} x={68} y={61} />
    </>
  );
}

function Kneeling({ look }: { look: Look }) {
  const skin = look.skin ?? SKIN;
  const sleeve = look.bareArms ? skin : look.shirt;
  return (
    <>
      {/* Shins folded back behind the knees */}
      <path d="M18 140Q6 134 8 145Q9 153 22 152L30 142Z" fill={skin} {...line} />
      <Limb d="M30 145H74" color={look.trousers} width={12} />
      <Limb d="M78 120L90 143" color={look.trousers} width={16} />
      <Limb d="M62 120L72 143" color={look.trousers} width={17} />
      <path d="M50 84Q70 75 90 84Q95 104 90 126Q70 133 50 126Q46 104 50 84Z" fill={look.shirt} {...line} />
      <g transform="translate(70 81) scale(.96 .95)">{look.chest}</g>
      {/* A plastic stool held overhead as punishment */}
      <Limb d="M53 90Q26 76 30 26" color={sleeve} width={10} />
      <Limb d="M87 90Q118 76 112 26" color={sleeve} width={10} />
      <Head look={look} sad x={68} y={55} />
      <g {...line} fill="#dd3430">
        <path d="M38 10L32-14H40L46 10ZM104 10L110-14H102L96 10ZM58 10L56-8H62L64 10ZM84 10L86-8H80L78 10Z" fill="#b92420" />
        <rect x="22" y="8" width="98" height="11" rx="4" />
      </g>
      <circle cx="30" cy="20" r="7" fill={skin} {...line} />
      <circle cx="112" cy="20" r="7" fill={skin} {...line} />
    </>
  );
}

/** A player's figure at a kneeling table. */
export function Figure({ seat, look }: { seat: Seat; look: number }) {
  const { kneeling, user } = seat;
  return (
    // The key replays the drop animation whenever the pose changes.
    <div key={String(kneeling)} className={`figure ${kneeling ? "kneeling" : "sitting"}`} role="img" aria-label={`${user.name} is ${kneeling ? "kneeling" : "sitting"}`}>
      <svg viewBox="0 -18 140 176" aria-hidden>
        <ellipse cx="68" cy="152" rx="62" ry="6" fill="rgb(70 45 10 / 0.28)" />
        {kneeling ? <Kneeling look={LOOKS[look]} /> : <Sitting look={LOOKS[look]} />}
      </svg>
    </div>
  );
}
