/**
 * Printed decoration of a Northern Vietnamese flower mat (chiếu hoa): a red
 * double-happiness medallion in the middle and rose sprays in the corners.
 * Shapes are separated by gaps, as dye dabbed through a paper stencil would be.
 */
const RED = "#b8202c";
const PINK = "#d9596a";
const GREEN = "#1f7a4d";
const GOLD = "#d99a1e";

function Rose({ x, y, r }: { x: number; y: number; r: number }) {
  const ring = (n: number, dist: number, rx: number, ry: number, fill: string, turn = 0) =>
    Array.from({ length: n }, (_, i) => (
      <ellipse key={i} cx={dist} rx={rx} ry={ry} fill={fill} transform={`rotate(${(360 / n) * i + turn})`} />
    ));
  return (
    <g transform={`translate(${x} ${y}) scale(${r / 40})`}>
      {ring(8, 30, 11, 10.5, RED)}
      {ring(6, 16, 7.5, 7, PINK, 15)}
      <circle r="6.5" fill={RED} />
      <circle r="2.5" fill={GOLD} />
    </g>
  );
}

function Leaf({ x, y, turn, size = 1 }: { x: number; y: number; turn: number; size?: number }) {
  return (
    <g transform={`translate(${x} ${y}) rotate(${turn}) scale(${size})`} fill={GREEN}>
      <path d="M0-1.5Q14-16 40-1.5Z" />
      <path d="M0 1.5Q14 16 40 1.5Z" />
    </g>
  );
}

function Corner({ at }: { at: string }) {
  return (
    <svg className={`mat-corner ${at}`} viewBox="0 0 240 240">
      <g fill="none" stroke={GREEN} strokeWidth="3.5" strokeLinecap="round">
        <path d="M100 62C150 40 186 44 214 30M62 100C40 150 44 186 30 214" />
        <path d="M168 44c10 18 26 20 34 12M44 168c18 10 20 26 12 34" />
      </g>
      <Leaf x={100} y={92} turn={42} size={1.15} />
      <Leaf x={112} y={70} turn={12} />
      <Leaf x={70} y={112} turn={78} />
      <Leaf x={128} y={44} turn={-28} size={0.8} />
      <Leaf x={44} y={128} turn={118} size={0.8} />
      <Leaf x={186} y={40} turn={24} size={0.7} />
      <Leaf x={40} y={186} turn={66} size={0.7} />
      <Rose x={66} y={66} r={44} />
      <Rose x={158} y={38} r={22} />
      <Rose x={38} y={158} r={22} />
      <circle cx="217" cy="28" r="7" fill={RED} />
      <circle cx="28" cy="217" r="7" fill={RED} />
    </svg>
  );
}

/** Double happiness, drawn rather than typed so no CJK font is needed. */
const HAPPINESS = "M20 0V18M60 0V18M2 8H78M7 18H33M47 18H73M9 27H31V39H9ZM49 27H71V39H49ZM12 44L15 51M28 44L25 51M52 44L55 51M68 44L65 51M-2 55H82M8 65H32V84H8ZM48 65H72V84H48Z";

function Medallion() {
  const around = (n: number, f: (i: number) => React.ReactNode) =>
    Array.from({ length: n }, (_, i) => (
      <g key={i} transform={`rotate(${(360 / n) * i})`}>
        {f(i)}
      </g>
    ));
  return (
    <svg className="mat-medallion" viewBox="-160 -160 320 320">
      <circle r="92" fill="none" stroke={RED} strokeWidth="5" />
      <circle r="83" fill="none" stroke={GREEN} strokeWidth="2.5" />
      {around(16, (i) => (
        <path d="M-15-99Q-17-124 0-136Q17-124 15-99Q0-106-15-99Z" fill={i % 2 ? PINK : RED} />
      ))}
      {around(16, () => (
        <path d="M0-140l5 8-5 8-5-8zM0-156a4 4 0 1 1 0 8 4 4 0 0 1 0-8" fill={GREEN} transform="rotate(11.25)" />
      ))}
      <path d={HAPPINESS} transform="translate(-52 -55) scale(1.3)" fill="none" stroke={RED} strokeWidth="6" />
    </svg>
  );
}

export function MatArt() {
  return (
    <div className="mat-art" aria-hidden>
      <div className="mat-frame" />
      <Corner at="nw" />
      <Corner at="ne" />
      <Corner at="sw" />
      <Corner at="se" />
      <Medallion />
    </div>
  );
}
