import { Cards } from "./Cards";
import { MatArt } from "./Mat";
import { Lobby } from "./Lobby";
import { RoomView } from "./Room";
import { dismiss, useStore } from "./store";

export function App() {
  const { me, room, connected } = useStore();
  return (
    <>
      {me === undefined ? <p className="loading">Loading…</p> : !me ? <Login /> : room ? <RoomView room={room} /> : <Lobby me={me} />}
      {me && !connected && <p className="offline" role="status">Connecting to the server…</p>}
      <Toasts />
    </>
  );
}

function Login() {
  const { config } = useStore();
  return (
    <main className="login">
      <div className="mat login-mat">
        <MatArt />
        <Cards cards={[0, 6, 9, 15, 16, 21, 26, 28, 35, 37, 42, 47, 51]} />
      </div>
      <h1>Thirteen</h1>
      <p>Tiến lên, Sâm and Phỏm with friends. Take a seat, or pull up a stool and watch.</p>
      {config.google && (
        <a className="button primary" href="/auth/google/login">
          Sign in with Google
        </a>
      )}
      <form action="/auth/guest" method="post">
        <input name="name" aria-label="Your name" placeholder="Your name" maxLength={24} required autoComplete="nickname" />
        <button className={config.google ? "" : "primary"}>Play as guest</button>
      </form>
      {config.dev_login && (
        <form action="/auth/dev">
          <input name="name" aria-label="Test player name" placeholder="Test player name" maxLength={24} required />
          <button>Enter as test player</button>
        </form>
      )}
    </main>
  );
}

function Toasts() {
  const { toasts } = useStore();
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} className={`toast ${t.kind}`}>
          <span>{t.text}</span>
          {t.action && (
            <button
              onClick={() => {
                t.action![1]();
                dismiss(t.id);
              }}
            >
              {t.action[0]}
            </button>
          )}
          <button className="plain" aria-label="Dismiss" onClick={() => dismiss(t.id)}>
            ✕
          </button>
        </div>
      ))}
    </div>
  );
}
