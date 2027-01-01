// Plays real games over HTTP and websockets with four test players and a viewer.
// Needs a running server with DEV_LOGIN=true:  node e2e/play.mjs [games]
import assert from "node:assert/strict";

const BASE = process.env.BASE_URL ?? "http://localhost:3000";
const GAMES = Number(process.argv[2] ?? 3);
const run = Date.now().toString(36);

const clients = [];
const errors = () => JSON.stringify(clients.flatMap((c) => c.msgs.filter((m) => m.type === "error").map((m) => `${c.name}: ${m.text}`)));

async function client(name) {
  const r = await fetch(`${BASE}/auth/dev?name=${name}-${run}`, { redirect: "manual" });
  const cookie = r.headers.getSetCookie().find((c) => c.startsWith("session=")).split(";")[0];
  const c = { name, cookie, msgs: [], room: null, waiters: [] };
  clients.push(c);
  c.api = (path, init) => fetch(BASE + "/api" + path, { ...init, headers: { cookie, "content-type": "application/json" } });
  c.open = () =>
    new Promise((ok, fail) => {
      c.ws = new WebSocket(BASE.replace("http", "ws") + "/ws", { headers: { cookie, origin: BASE } });
      c.ws.onopen = ok;
      c.ws.onerror = fail;
      c.ws.onmessage = (e) => {
        const m = JSON.parse(e.data);
        c.msgs.push(m);
        if (m.type === "hello") c.me = m.me;
        if (m.type === "room") c.room = m;
        c.waiters = c.waiters.filter((w) => !w(m));
      };
    });
  c.send = (m) => c.ws.send(JSON.stringify(m));
  c.until = (test, what) =>
    new Promise((ok, fail) => {
      const t = setTimeout(() => fail(new Error(`${name}: timed out waiting for ${what}; errors: ${errors()}`)), 20000);
      c.waiters.push((m) => test(m) && (clearTimeout(t), ok(m), true));
    });
  await c.open();
  return c;
}

const [a, b, c, d, v, x] = await Promise.all(["An", "Binh", "Chi", "Dung", "Viewer", "Extra"].map(client));
const players = [a, b, c, d];

// Auth
assert.equal((await fetch(BASE + "/api/me")).status, 401);
await assert.rejects(
  new Promise((ok, no) => {
    const w = new WebSocket(BASE.replace("http", "ws") + "/ws", { headers: { cookie: a.cookie, origin: "https://evil.example" } });
    w.onopen = ok;
    w.onerror = () => no(new Error("refused"));
  }),
);

// Guests: same-origin only, own account each time, no taking a name that is online
const guest = (name, headers = {}) =>
  fetch(BASE + "/auth/guest", { method: "POST", redirect: "manual", headers: { origin: BASE, ...headers }, body: new URLSearchParams({ name }) });
let g = await guest("Guest " + run);
assert.equal(g.headers.get("location"), "/");
assert(g.headers.getSetCookie()[0].startsWith("session="));
assert.equal((await guest("x", { origin: "https://evil.example" })).status, 403);
assert.equal((await guest(a.me.name.toUpperCase())).headers.get("location"), "/?login=taken");
assert.equal((await guest(" ")).headers.get("location"), "/?login=name");
// Test login must not work for requests that came through a tunnel
assert.equal((await fetch(BASE + "/auth/dev?name=An", { redirect: "manual", headers: { "cf-connecting-ip": "1.2.3.4" } })).status, 404);

// Room set-up
let wait = a.until((m) => m.type === "room", "room");
a.send({ type: "create", name: "e2e", private: true, bet: 10, turn_secs: 10, kneel: true });
const { code } = await wait;
for (const p of [b, c, d]) {
  wait = p.until((m) => m.type === "room" && m.you_seat !== null, "seat");
  p.send({ type: "join", code, sit: true });
  await wait;
}
wait = v.until((m) => m.type === "room", "viewer room");
v.send({ type: "join", code });
await wait;
wait = b.until((m) => m.type === "error", "start refused");
b.send({ type: "start" });
await wait;

// Bots follow the help the server sends, so this also checks that it is always legal.
function act(p) {
  const { game, hand, you_seat, kind } = p.room;
  const state = JSON.stringify([{ ...game, turn_left_ms: 0 }, hand]);
  if (!game || p.acted === state) return;
  p.acted = state;
  if (game.declaring) return game.may_declare && p.send({ type: "declare", yes: p === b && Math.random() < 0.3 });
  if (game.turn !== you_seat) return;
  if (kind === "phom") {
    assert.deepEqual([...game.mine.melds.flat(), ...game.mine.rest].sort(), [...hand].sort());
    if (game.drawing) p.send({ type: game.mine.can_eat ? "eat" : "draw" });
    else p.send({ type: "play", cards: [game.mine.suggest] });
  } else if (!game.pile.length) {
    // Lead a pair now and then so answers are not only singles.
    const at = hand.findIndex((c, i) => c >> 2 === hand[i + 1] >> 2 && (kind !== "north" || (c & 2) === (hand[i + 1] & 2)));
    const ok = at >= 0 && game.must_include === null && hand.length > 2;
    const next = [1, 2, 3, 4].map((k) => p.room.seats[(you_seat + k) % p.room.seats.length]).find((s) => s?.in_game && s.place === null);
    const single = kind === "sam" && next?.cards === 1 ? hand.at(-1) : hand[0];
    p.send({ type: "play", cards: ok ? hand.slice(at, at + 2) : [single] });
  } else p.send(game.options.length ? { type: "play", cards: game.options[0][1] } : { type: "pass" });
}

const kneeling = new Set();
const knelt = {};
const order = [...Array(GAMES).fill("south"), ...["north", "sam", "phom"].flatMap((k) => Array(GAMES).fill(k))];
for (const [n, kind] of order.entries()) {
  if (a.room.kind !== kind) {
    wait = a.until((m) => m.type === "room" && m.kind === kind, "game change");
    a.send({ type: "set_game", game: kind });
    await wait;
  }
  const done = players.map((p) => p.until((m) => m.type === "room" && m.result && !m.game, "game over"));
  for (const p of players)
    p.waiters.push((m) => {
      if (m.type !== "room") return false;
      if (m.game && p.last !== JSON.stringify([{ ...m.game, turn_left_ms: 0 }, m.hand])) {
        p.last = JSON.stringify([{ ...m.game, turn_left_ms: 0 }, m.hand]);
        // Stay below the server's limit of 10 commands per second.
        setTimeout(act, 40, p);
      }
      return !!m.result && !m.game;
    });
  a.send({ type: "start" });
  const [end] = await Promise.all(done);
  assert.equal(end.result.rows.reduce((s, r) => s + r.delta, 0), 0);
  for (const r of end.result.rows) {
    if (r.place === 1) kneeling.delete(r.user.id);
    else if (r.place === 4 || r.cong) kneeling.add(r.user.id);
    knelt[r.user.id] = (knelt[r.user.id] ?? 0) + (kneeling.has(r.user.id) ? 1 : 0);
  }
  const seated = end.seats.filter(Boolean);
  assert.deepEqual(seated.map((s) => s.knelt), seated.map((s) => knelt[s.user.id]));
  assert.deepEqual(seated.map((s) => s.kneeling), seated.map((s) => kneeling.has(s.user.id)));
  console.log(`${kind} ${n + 1}:`, end.result.rows.map((r) => `${r.user.name.split("-")[0]} ${r.delta}`).join(", "));
}

// Viewers never receive a hand; players only see their own.
assert(v.msgs.some((m) => m.type === "room" && m.game));
assert(v.msgs.filter((m) => m.type === "room").every((m) => m.hand.length === 0 && !m.game?.mine && !m.game?.options?.length));
// Fine: the refused start above, and answering just after someone else declared Sâm.
const fine = ["Only the host can deal", "Play has already begun"];
const illegal = players.flatMap((p) => p.msgs.filter((m) => m.type === "error").map((m) => m.text)).filter((t) => !fine.includes(t));
assert.deepEqual(illegal, [], "the server never suggests an illegal move");
wait = a.until((m) => m.type === "room" && m.kind === "south" && m.next_deal_ms > 9000, "back to south with a new countdown");
const dealt = a.until((m) => m.type === "chat" && m.text === "Cards dealt", "the next game dealing itself");
a.send({ type: "set_game", game: "south" });
await wait;
assert(players.every((p) => p.msgs.filter((m) => m.type === "room" && m.game).every((m) => !JSON.stringify(m.seats).includes('"hand"'))));

// Mid-game: chat from a viewer, direct message, invite, reconnect, auto-play after leaving
await dealt;
await a.until((m) => m.type === "room", "new game");
if (a.room.game) {
  wait = a.until((m) => m.type === "chat" && m.text === "nice cards <b>" && m.spectator, "viewer chat");
  v.send({ type: "chat", text: "nice cards <b>" });
  await wait;
  wait = b.until((m) => m.type === "dm" && m.message.body === "hi", "direct message");
  x.send({ type: "dm", to: b.me.id, text: "hi" });
  await wait;
  const [talk] = await (await b.api("/conversations")).json();
  assert.deepEqual([talk.id, talk.name, talk.last, talk.unread], [x.me.id, x.me.name, "hi", 1]);
  assert.equal((await b.api(`/messages/${x.me.id}/read`, { method: "POST" })).status, 204);
  assert.equal((await (await b.api("/conversations")).json())[0].unread, 0);
  assert.deepEqual(await (await v.api(`/messages/${b.me.id}`)).json(), [], "threads are private");
  wait = x.until((m) => m.type === "invite" && m.code === code, "invite");
  a.send({ type: "invite", user_id: x.me.id });
  await wait;

  const before = c.room.hand;
  wait = a.until((m) => m.type === "room" && !m.seats[2].online, "offline flag");
  c.ws.close();
  await wait;
  await c.open();
  wait = c.until((m) => m.type === "room", "rejoin");
  c.send({ type: "join", code });
  assert.deepEqual((await wait).hand, before, "same hand after reconnecting");

  const turn = a.room.game.turn;
  wait = v.until((m) => m.type === "room" && m.seats[turn]?.auto, "auto-play");
  const moved = v.until((m) => m.type === "room" && m.game?.turn !== turn, "turn moves on");
  players[turn].send({ type: "leave" });
  await wait;
  await moved;
  if (v.room.game?.turn !== undefined && v.room.seats[turn]?.in_game) {
    wait = players[turn].until((m) => m.type === "room" && m.you_seat === turn && !m.seats[turn].auto, "return to seat");
    players[turn].send({ type: "join", code, sit: true });
    await wait;
  }
}

// Sâm seats five; the other games four
const five = await Promise.all(["V1", "V2", "V3", "V4", "V5"].map(client));
wait = five[0].until((m) => m.type === "room", "second room");
five[0].send({ type: "create", name: "five", private: false, bet: 10, turn_secs: 10, kneel: true, game: "sam" });
const second = (await wait).code;
for (const p of five.slice(1)) {
  wait = p.until((m) => m.type === "room" && m.you_seat !== null, "one of five seats");
  p.send({ type: "join", code: second, sit: true });
  await wait;
}
const ended = five[0].until((m) => m.type === "room" && m.result, "five-player game over");
const bots = setInterval(() => five.forEach((p) => p.room.game && act(p)), 60);
five[0].send({ type: "start" });
const { rows } = (await ended).result;
clearInterval(bots);
assert.equal(rows.length, 5);
assert.equal(rows.reduce((s, r) => s + r.delta, 0), 0);
console.log("sam with five:", rows.map((r) => `${r.user.name.split("-")[0]} ${r.delta}`).join(", "));
wait = five[0].until((m) => m.type === "error" && m.text.startsWith("Only four"), "five cannot play the others");
five[0].send({ type: "set_game", game: "phom" });
await wait;
wait = five[0].until((m) => m.type === "room" && !m.seats[1], "a free seat");
five[1].send({ type: "stand" });
await wait;
wait = five[0].until((m) => m.type === "room" && m.kind === "phom", "four play on");
five[0].send({ type: "set_game", game: "phom" });
assert.deepEqual((await wait).seats.map((s) => s.user.id), [0, 4, 2, 3].map((i) => five[i].me.id));
five[0].send({ type: "pause" });

// Results reached the database
await new Promise((r) => setTimeout(r, 300));
assert((await (await a.api("/history")).json()).length >= GAMES);
for (const u of await (await five[0].api("/leaderboard")).json())
  assert.equal(u.first + u.second + u.third + u.fourth + u.last, u.games);
const [mine] = await (await a.api("/stats")).json();
assert.equal(mine.first + mine.second + mine.third + mine.fourth + mine.last, mine.games);
assert(mine.games >= GAMES);
assert.equal(mine.name, a.me.name);
assert((await (await a.api("/leaderboard")).json()).every((u) => u.id && u.name && u.games > 0));
assert.equal((await (await x.api("/stats")).json()).length, 0);
assert.equal((await (await a.api("/me")).json()).points, a.room.seats[0]?.user.points ?? a.me.points);
assert.equal((await a.api("/logout", { method: "POST" })).status, 204);
assert.equal((await a.api("/me")).status, 401);
console.log("all checks passed");
process.exit(0);
