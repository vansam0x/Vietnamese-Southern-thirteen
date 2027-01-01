import { create } from "zustand";

export type User = { id: number; name: string; avatar: string | null; points: number };
export type Kind = "south" | "north" | "sam" | "phom";
export const GAMES: Record<Kind, string> = {
  south: "Southern Tiến lên",
  north: "Northern Tiến lên",
  sam: "Sâm lốc",
  phom: "Phỏm",
};
export const KINDS = Object.keys(GAMES) as Kind[];

export type LobbyRoom = {
  seats: number;
  kind: Kind;
  code: string;
  name: string;
  bet: number;
  turn_secs: number;
  kneel: boolean;
  playing: boolean;
  players: User[];
  spectators: number;
};
export type Seat = {
  user: User;
  online: boolean;
  auto: boolean;
  in_game: boolean;
  cards: number;
  passed: boolean;
  cong: boolean;
  place: number | null;
  kneeling: boolean;
  /** Games spent kneeling at this table */
  knelt: number;
};
export type ResultRow = { user: User; place: number; cong: boolean; delta: number; hand: number[]; note: string | null };
type Turn = { turn: number; turn_left_ms: number };
export type ShedGame = Turn & {
  must_include: number | null;
  pile: { seat: number; cards: number[] }[];
  declaring: boolean;
  may_declare: boolean;
  declarer: number | null;
  /** For each card that can be played now: the cheapest legal play containing it */
  options: [number, number[]][];
};
export type Board = { seat: number; discards: number[]; eaten: number[]; melds: number[][]; laid: boolean };
export type PhomGame = Turn & {
  drawing: boolean;
  stock: number;
  offer: number | null;
  boards: Board[];
  mine: null | { melds: number[][]; rest: number[]; can_eat: boolean; last_turn: boolean; suggest: number | null };
};
export const isPhom = (g: ShedGame | PhomGame): g is PhomGame => "stock" in g;
export type Room = {
  kind: Kind;
  code: string;
  name: string;
  private: boolean;
  bet: number;
  turn_secs: number;
  kneel: boolean;
  host: number;
  seats: (Seat | null)[];
  you_seat: number | null;
  hand: number[];
  game: null | ShedGame | PhomGame;
  /** Until the next game deals itself; null when it will not */
  next_deal_ms: number | null;
  result: null | { rows: ResultRow[]; instant: string | null };
  spectators: User[];
};
export type Chat = { from: User | null; spectator: boolean; text: string; important: boolean; at: string };
export type DM = { id: number; from_id: number; to_id: number; body: string; created_at: string };
export type Conversation = User & { last: string; last_at: string; unread: number };
export type Toast = { id: number; kind: "error" | "event" | "note"; text: string; action?: [string, () => void] };
export type Panel = "table" | "messages" | "people";

export type Config = { google: boolean; dev_login: boolean; public_url: string | null };

type State = {
  /** undefined while loading, null when signed out */
  me: User | null | undefined;
  config: Config;
  connected: boolean;
  lobby: { rooms: LobbyRoom[]; online: User[] };
  room: Room | null;
  chat: Chat[];
  chatUnseen: boolean;
  toasts: Toast[];
  conversations: Conversation[];
  thread: { user: User; messages: DM[] } | null;
  panel: Panel;
  /** Side panel visibility on narrow screens */
  panelOpen: boolean;
};

export const useStore = create<State>(() => ({
  me: undefined,
  config: { google: false, dev_login: false, public_url: null },
  connected: false,
  lobby: { rooms: [], online: [] },
  room: null,
  chat: [],
  chatUnseen: false,
  toasts: [],
  conversations: [],
  thread: null,
  panel: "messages",
  panelOpen: false,
}));
const { getState: get, setState: set } = useStore;

// ---- toasts ----

let toastId = 0;
export function toast(kind: Toast["kind"], text: string, action?: Toast["action"]) {
  const id = ++toastId;
  set((s) => ({ toasts: [...s.toasts.slice(-3), { id, kind, text, action }] }));
  setTimeout(() => dismiss(id), action ? 12000 : 5000);
}
export const dismiss = (id: number) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));

// ---- http ----

export async function api<T>(path: string, method = "GET", body?: unknown): Promise<T> {
  const r = await fetch("/api" + path, {
    method,
    headers: body ? { "content-type": "application/json" } : {},
    body: body ? JSON.stringify(body) : undefined,
  });
  if (r.status === 401) set({ me: null });
  if (!r.ok) throw new Error((await r.text()) || "The server could not answer. Try again.");
  return r.status === 204 ? (undefined as T) : r.json();
}

// ---- websocket ----

let ws: WebSocket | null = null;
let retry = 0;
let signedOut = false;
let version = "";

export function send(msg: object) {
  if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
  else toast("error", "You are offline. Reconnecting.");
}

const roomInPath = () => location.pathname.match(/^\/room\/([A-Za-z0-9]+)\/?$/)?.[1].toUpperCase();

function go(path: string) {
  if (location.pathname !== path) history.pushState(null, "", path);
}

const LOGIN_PROBLEMS: Record<string, string> = {
  failed: "Google sign-in did not finish. Try again.",
  name: "Names must be 1 to 24 characters.",
  taken: "Someone at the tables already uses that name. Pick another.",
  busy: "Too many people are joining right now. Try again in a few seconds.",
};

export async function boot() {
  const problem = new URLSearchParams(location.search).get("login");
  if (problem) {
    toast("error", LOGIN_PROBLEMS[problem] ?? LOGIN_PROBLEMS.failed);
    history.replaceState(null, "", "/");
  }
  addEventListener("popstate", () => {
    const code = roomInPath();
    const room = get().room;
    if (code && code !== room?.code) send({ type: "join", code });
    else if (!code && room) send({ type: "leave" });
  });
  try {
    set({ config: await api("/config") });
    const r = await fetch("/api/me");
    if (!r.ok) {
      // Remember an invite link across the sign-in redirect.
      if (roomInPath()) sessionStorage.setItem("next", location.pathname);
      return set({ me: null });
    }
    set({ me: await r.json() });
  } catch {
    setTimeout(boot, 3000);
    return;
  }
  const next = sessionStorage.getItem("next");
  sessionStorage.removeItem("next");
  if (next && location.pathname === "/") history.replaceState(null, "", next);
  loadConversations();
  connect();
}

function connect() {
  ws = new WebSocket(`${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`);
  ws.onopen = () => {
    retry = 0;
    set({ connected: true });
    const code = roomInPath();
    if (code) send({ type: "join", code });
  };
  ws.onmessage = (e) => receive(JSON.parse(e.data));
  ws.onclose = () => {
    set({ connected: false });
    if (signedOut) return;
    setTimeout(async () => {
      const r = await fetch("/api/me").catch(() => null);
      if (r?.status === 401) set({ me: null, room: null });
      else connect();
    }, Math.min(1000 * 2 ** retry++, 10000));
  };
}

function receive(m: any) {
  const s = get();
  switch (m.type) {
    case "hello":
      // The server came back with a newer web build. Games do not survive a restart, so reloading loses nothing.
      if (version && version !== m.version) return location.reload();
      version = m.version;
      return set({ me: m.me });
    case "lobby": {
      const mine = m.online.find((u: User) => u.id === s.me?.id);
      return set({ lobby: { rooms: m.rooms, online: m.online }, me: mine ?? s.me });
    }
    case "room":
      if (s.room?.code !== m.code) {
        go(`/room/${m.code}`);
        set({ panel: "table", chatUnseen: false });
      }
      return set({ room: m });
    case "left":
      go("/");
      return set({ room: null, chat: [], toasts: s.toasts.filter((t) => t.kind !== "event"), panel: "messages", panelOpen: false });
    case "chat_history":
      return set({ chat: m.messages });
    case "chat": {
      if (m.important) toast("event", m.text);
      const hidden = s.panel !== "table" || (!s.panelOpen && matchMedia("(max-width: 900px)").matches);
      return set({ chat: [...s.chat.slice(-199), m], chatUnseen: s.chatUnseen || (hidden && !!m.from) });
    }
    case "error":
      return toast("error", m.text);
    case "invite":
      return toast("note", `${m.from.name} invites you to ${m.room}`, [
        "Join table",
        () => send({ type: "join", code: m.code, sit: true }),
      ]);
    case "dm": {
      const mine = m.from.id === s.me?.id;
      const other = mine ? m.message.to_id : m.from.id;
      const open = s.thread?.user.id === other;
      if (open) set({ thread: { ...s.thread!, messages: [...s.thread!.messages, m.message] } });
      const visible = open && s.panel === "messages" && !document.hidden;
      if (!mine && visible) api(`/messages/${other}/read`, "POST").then(loadConversations, () => {});
      else loadConversations();
      if (!mine && !visible) toast("note", `${m.from.name}: ${m.message.body}`, ["Reply", () => openThread(m.from)]);
    }
  }
}

// ---- actions ----

export const loadConversations = () =>
  api<Conversation[]>("/conversations").then(
    (conversations) => set({ conversations }),
    () => {},
  );

export async function openThread(user: User) {
  set({ panel: "messages", panelOpen: true, thread: { user, messages: [] } });
  try {
    const messages = await api<DM[]>(`/messages/${user.id}`);
    if (get().thread?.user.id !== user.id) return;
    set({ thread: { user, messages } });
    await api(`/messages/${user.id}/read`, "POST");
    loadConversations();
  } catch (e) {
    toast("error", (e as Error).message);
  }
}
export const closeThread = () => set({ thread: null });
export const showPanel = (panel: Panel) =>
  set((s) => ({ panel, panelOpen: true, chatUnseen: panel === "table" ? false : s.chatUnseen }));
export const hidePanel = () => set({ panelOpen: false });

export async function logout() {
  signedOut = true;
  await api("/logout", "POST").catch(() => {});
  location.href = "/";
}

export async function copyInvite(code?: string) {
  // Ask every time: the public address changes whenever the tunnel restarts.
  const config = await api<Config>("/config").catch(() => get().config);
  const link = (config.public_url ?? location.origin) + (code ? `/room/${code}` : "");
  try {
    await navigator.clipboard.writeText(link);
    toast("note", "Invite link copied");
  } catch {
    toast("note", link);
  }
}
