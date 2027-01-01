import { useEffect, useState } from "react";
import { Avatar } from "./Cards";
import { Rules } from "./Rules";
import { SidePanel, PanelButton } from "./SidePanel";
import { api, copyInvite, logout, GAMES, KINDS, send, toast, useStore, type Kind, type User } from "./store";

const TABS = ["Tables", "Leaderboard", "My games", "Rules"] as const;

export function Lobby({ me }: { me: User }) {
  const [tab, setTab] = useState<(typeof TABS)[number]>("Tables");
  return (
    <div className="shell">
      <header>
        <span className="logo">Thirteen</span>
        <nav aria-label="Main">
          {TABS.map((t) => (
            <button key={t} className="plain" aria-current={t === tab ? "page" : undefined} onClick={() => setTab(t)}>
              {t}
            </button>
          ))}
        </nav>
        <button onClick={() => copyInvite()}>Copy link for friends</button>
        <PanelButton />
        <Profile me={me} />
      </header>
      <main className="lobby">
        {tab === "Tables" && <Tables />}
        {tab === "Leaderboard" && <Leaderboard me={me} />}
        {tab === "My games" && <History />}
        {tab === "Rules" && <Rules />}
      </main>
      <SidePanel />
    </div>
  );
}

function Profile({ me }: { me: User }) {
  const [name, setName] = useState(me.name);
  const rename = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await api("/me", "PATCH", { name });
      toast("note", "Name saved");
    } catch (err) {
      toast("error", (err as Error).message);
    }
  };
  return (
    <details className="profile">
      <summary>
        <Avatar user={me} />
        <span className="profile-name">{me.name}</span>
        <b>{me.points}</b>
      </summary>
      <form onSubmit={rename}>
        <label>
          Display name
          <input value={name} maxLength={24} onChange={(e) => setName(e.target.value)} required />
        </label>
        <button>Save name</button>
        <button type="button" onClick={logout}>
          Sign out
        </button>
      </form>
    </details>
  );
}

function Tables() {
  const { lobby, me } = useStore();
  const [code, setCode] = useState("");
  const [isPrivate, setPrivate] = useState(false);
  const [kneel, setKneel] = useState(true);
  const create = (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    send({
      type: "create",
      game: f.get("game"),
      name: f.get("name"),
      private: isPrivate,
      kneel,
      bet: Number(f.get("bet")),
      turn_secs: Number(f.get("turn_secs")),
    });
  };
  return (
    <div className="tables">
      <section>
        <h1>Open tables</h1>
        {lobby.rooms.length === 0 && <p className="empty">No open tables yet. Open one and invite three friends.</p>}
        <ul className="room-list">
          {lobby.rooms.map((r) => (
            <li key={r.code}>
              <div className="mat mini-mat" aria-hidden>
                {Array.from({ length: r.seats }, (_, i) => (r.players[i] ? <Avatar key={i} user={r.players[i]} /> : <span key={i} className="avatar vacant" />))}
              </div>
              <div className="room-info">
                <h2>{r.name}</h2>
                <p>
                  <b>{GAMES[r.kind]}</b>
                </p>
                <p>
                  {r.playing ? "Game on" : "Waiting"}, {r.players.length} of {r.seats} seated
                  {r.spectators > 0 && `, ${r.spectators} watching`}
                </p>
                <p>
                  Stake {r.bet}, {r.turn_secs} s per turn{r.kneel && ", last place kneels"}
                </p>
              </div>
              <div className="room-actions">
                {r.players.some((p) => p.id === me?.id) ? (
                  <button className="primary" onClick={() => send({ type: "join", code: r.code, sit: true })}>
                    Return to your seat
                  </button>
                ) : (
                  <>
                    <button className="primary" disabled={r.players.length === r.seats} onClick={() => send({ type: "join", code: r.code, sit: true })}>
                      Take a seat
                    </button>
                    <button onClick={() => send({ type: "join", code: r.code })}>Watch</button>
                  </>
                )}
              </div>
            </li>
          ))}
        </ul>
      </section>
      <aside>
        <form onSubmit={create}>
          <h2>Open a table</h2>
          <label>
            Table name
            <input name="name" maxLength={40} placeholder="Friday night cards" />
          </label>
          <label>
            Game
            <select name="game" defaultValue={localStorage.getItem("game") ?? "south"} onChange={(e) => localStorage.setItem("game", e.target.value)}>
              {KINDS.map((k) => (
                <option key={k} value={k}>
                  {GAMES[k]}
                </option>
              ))}
            </select>
          </label>
          <div className="pair">
            <label>
              Stake (points)
              <input name="bet" type="number" min={1} max={1000} defaultValue={10} required />
            </label>
            <label>
              Turn time
              <select name="turn_secs" defaultValue="20">
                <option value="15">15 s</option>
                <option value="20">20 s</option>
                <option value="30">30 s</option>
                <option value="60">60 s</option>
              </select>
            </label>
          </div>
          <label className="check">
            <input type="checkbox" checked={isPrivate} onChange={(e) => setPrivate(e.target.checked)} />
            Private, only people with the code can find it
          </label>
          <label className="check">
            <input type="checkbox" checked={kneel} onChange={(e) => setKneel(e.target.checked)} />
            Kneeling table: last place kneels until they finish first
          </label>
          <button className="primary">Open table</button>
        </form>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            send({ type: "join", code });
          }}
        >
          <h2>Have a code?</h2>
          <label>
            Table code
            <input className="code" value={code} onChange={(e) => setCode(e.target.value.toUpperCase())} maxLength={6} required autoComplete="off" />
          </label>
          <button>Go to table</button>
        </form>
      </aside>
    </div>
  );
}

function useLoad<T>(path: string) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    api<T>(path).then(setData, (e) => setError(e.message));
  }, [path]);
  return { data, error };
}

export const signed = (n: number) => (n > 0 ? `+${n}` : n < 0 ? `−${-n}` : "0");

type Stats = User & { games: number; first: number; second: number; third: number; fourth: number; last: number; burned: number };
const STAT_COLUMNS = [
  ["first", "First"],
  ["second", "Second"],
  ["third", "Third"],
  ["fourth", "Fourth"],
  ["last", "Last"],
  ["burned", "Burned"],
  ["games", "Games"],
] as const;

/** Fourth without being last takes five players, so most tables never need the column. */
const statColumns = (rows: Stats[]) => STAT_COLUMNS.filter(([k]) => k !== "fourth" || rows.some((u) => u.fourth > 0));

function Leaderboard({ me }: { me: User }) {
  const [kind, setKind] = useState<Kind | "">("");
  const { data, error } = useLoad<Stats[]>(kind ? `/leaderboard?game=${kind}` : "/leaderboard");
  return (
    <section>
      <h1>Leaderboard</h1>
      <label className="filter">
        Places in
        <select value={kind} onChange={(e) => setKind(e.target.value as Kind | "")}>
          <option value="">All games</option>
          {KINDS.map((k) => (
            <option key={k} value={k}>
              {GAMES[k]}
            </option>
          ))}
        </select>
      </label>
      {error && <p>{error}</p>}
      {data?.length === 0 && <p className="empty">Nobody has finished a game yet.</p>}
      {!!data?.length && (
        <>
          <div className="table-scroll">
            <table className="stats">
              <thead>
                <tr>
                  <th>Rank</th>
                  <th>Player</th>
                  <th>Points</th>
                  {statColumns(data).map(([k, label]) => <th key={k}>{label}</th>)}
                </tr>
              </thead>
              <tbody>
                {data.map((u, i) => (
                  <tr key={u.id} className={u.id === me.id ? "mine" : ""}>
                    <td>{i + 1}</td>
                    <td className="who"><Avatar user={u} />{u.name}</td>
                    <td>{u.points}</td>
                    {statColumns(data).map(([k]) => <td key={k}>{u[k]}</td>)}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="note">Burned games also count as last. Points are shared by all games.</p>
        </>
      )}
    </section>
  );
}

function MyStats() {
  const { data } = useLoad<Stats[]>("/stats");
  const s = data?.[0];
  if (!s) return null;
  return (
    <dl className="my-stats">
      {statColumns([s]).map(([k, label]) => (
        <div key={k}>
          <dt>{label}</dt>
          <dd>
            {s[k]}
            {k !== "games" && <small> {Math.round((100 * s[k]) / s.games)}%</small>}
          </dd>
        </div>
      ))}
    </dl>
  );
}

type Played = { id: number; kind: Kind; room_name: string; ended_at: string; place: number; cong: boolean; delta: number; opponents: string[] };
export const PLACES = ["", "First", "Second", "Third", "Fourth", "Last"];

function History() {
  const { data, error } = useLoad<Played[]>("/history");
  return (
    <section>
      <h1>My games</h1>
      <MyStats />
      {error && <p>{error}</p>}
      {data?.length === 0 && <p className="empty">Your finished games will show up here.</p>}
      {!!data?.length && (
        <table>
          <thead>
            <tr><th>When</th><th>Game</th><th>Table</th><th>Against</th><th>Result</th><th>Points</th></tr>
          </thead>
          <tbody>
            {data.map((g) => (
              <tr key={g.id}>
                <td>{new Date(g.ended_at).toLocaleString("en-GB", { dateStyle: "medium", timeStyle: "short" })}</td>
                <td>{GAMES[g.kind]}</td>
                <td>{g.room_name}</td>
                <td>{g.opponents.join(", ")}</td>
                <td>{g.cong ? "Burned" : g.place === g.opponents.length + 1 ? "Last" : PLACES[g.place]}</td>
                <td>{signed(g.delta)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
