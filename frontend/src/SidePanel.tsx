import { useEffect, useRef, useState } from "react";
import { Avatar } from "./Cards";
import { closeThread, hidePanel, openThread, send, showPanel, useStore, type Panel, type User } from "./store";

const unreadCount = (c: { unread: number }[]) => c.reduce((n, x) => n + x.unread, 0);

/** Opens the panel on narrow screens, where it is an overlay. */
export function PanelButton() {
  const { room, conversations, chatUnseen, panel } = useStore();
  const n = unreadCount(conversations);
  return (
    <button className="panel-button" onClick={() => showPanel(panel)}>
      {room ? "Chat" : "Messages"}
      {(n > 0 || (room && chatUnseen)) && <span className="dot" aria-label="New messages" />}
    </button>
  );
}

export function SidePanel() {
  const { room, panel, panelOpen, conversations, chatUnseen } = useStore();
  const unread = unreadCount(conversations);
  const tabs: [Panel, string, boolean][] = [
    ...(room ? [["table", "Table", chatUnseen] as [Panel, string, boolean]] : []),
    ["messages", unread ? `Messages (${unread})` : "Messages", unread > 0],
    ["people", "People", false],
  ];
  return (
    <aside className={`side ${panelOpen ? "open" : ""}`} aria-label="Chat and people">
      <div className="side-tabs">
        {tabs.map(([id, label, dot]) => (
          <button key={id} className="plain" aria-current={panel === id || undefined} onClick={() => showPanel(id)}>
            {label}
            {dot && <span className="dot" />}
          </button>
        ))}
        <button className="plain side-close" aria-label="Close panel" onClick={hidePanel}>
          ✕
        </button>
      </div>
      {panel === "table" && room && <TableChat />}
      {panel === "messages" && <Messages />}
      {panel === "people" && <People />}
    </aside>
  );
}

function Composer({ label, max, onSend }: { label: string; max: number; onSend: (text: string) => void }) {
  const [text, setText] = useState("");
  return (
    <form
      className="composer"
      onSubmit={(e) => {
        e.preventDefault();
        if (text.trim()) onSend(text);
        setText("");
      }}
    >
      <input aria-label={label} placeholder={label} maxLength={max} value={text} onChange={(e) => setText(e.target.value)} />
      <button>Send</button>
    </form>
  );
}

/** Scroll container that follows new content. */
function Log({ size, children }: { size: number; children: React.ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    ref.current!.scrollTop = ref.current!.scrollHeight;
  }, [size]);
  return (
    <div className="log" ref={ref}>
      {children}
    </div>
  );
}

function TableChat() {
  const { chat } = useStore();
  return (
    <>
      <Log size={chat.length && Date.parse(chat[chat.length - 1].at)}>
        {chat.map((m, i) =>
          m.from ? (
            <p key={i}>
              <b>{m.from.name}</b>
              {m.spectator && <small> (watching)</small>} {m.text}
            </p>
          ) : (
            <p key={i} className={m.important ? "sys big" : "sys"}>
              {m.text}
            </p>
          ),
        )}
      </Log>
      <Composer label="Message the table" max={300} onSend={(text) => send({ type: "chat", text })} />
    </>
  );
}

function Messages() {
  const { thread, conversations, me } = useStore();
  if (thread)
    return (
      <>
        <div className="thread-head">
          <button onClick={closeThread}>Back</button>
          <Avatar user={thread.user} />
          <b>{thread.user.name}</b>
        </div>
        <Log size={thread.messages.length}>
          {thread.messages.map((m) => (
            <p key={m.id} className={m.from_id === me?.id ? "bubble own" : "bubble"}>
              {m.body}
            </p>
          ))}
        </Log>
        <Composer key={thread.user.id} label={`Message ${thread.user.name}`} max={1000} onSend={(text) => send({ type: "dm", to: thread.user.id, text })} />
      </>
    );
  return (
    <div className="log">
      {conversations.length === 0 && <p className="empty">No messages yet. Pick someone under People to start talking.</p>}
      {conversations.map((c) => (
        <button key={c.id} className="plain person" onClick={() => openThread(c)}>
          <Avatar user={c} />
          <span>
            <b>{c.name}</b>
            <small>{c.last}</small>
          </span>
          {c.unread > 0 && <span className="count">{c.unread}</span>}
        </button>
      ))}
    </div>
  );
}

function People() {
  const { lobby, me, room } = useStore();
  const here = new Set([...(room?.spectators ?? []), ...(room?.seats.flatMap((s) => (s ? [s.user] : [])) ?? [])].map((u) => u.id));
  const others = lobby.online.filter((u) => u.id !== me?.id);
  const row = (u: User) => (
    <div key={u.id} className="person">
      <Avatar user={u} />
      <span>
        <b>{u.name}</b>
        <small>{u.points} points</small>
      </span>
      {room && !here.has(u.id) && <button onClick={() => send({ type: "invite", user_id: u.id })}>Invite</button>}
      <button onClick={() => openThread(u)}>Message</button>
    </div>
  );
  return (
    <div className="log">
      {room && room.spectators.length > 0 && (
        <>
          <h3>Watching this table</h3>
          {room.spectators.map((u) => (u.id === me?.id ? <p key={u.id}>You</p> : row(u)))}
        </>
      )}
      <h3>Online now</h3>
      {others.length === 0 && <p className="empty">Nobody else is online.</p>}
      {others.map(row)}
    </div>
  );
}
