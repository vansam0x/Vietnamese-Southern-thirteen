# Thirteen

Play Vietnamese card games in the browser: two to four players per table (five for Sâm lốc), any number of viewers, table chat, direct messages and live notifications.

- **Games:** Tiến lên miền Nam, Tiến lên miền Bắc, Sâm lốc and Phỏm. Pick one when opening a table; the host can switch between deals. The host deals the first game; after that the next one starts 10 seconds after each result, until the host presses **Pause**.
- **Help while playing:** with something on the table, one click picks the whole pair, straight or other combination that beats it (**Smart pick**, can be turned off). Cards that cannot be played are dimmed, and **Hint** steps through your options.

- **Server:** Rust (axum, sqlx). It owns the deck and every rule; browsers only ever receive their own hand.
- **Web:** React and TypeScript, served by the same server.
- **Database:** PostgreSQL for accounts, sessions, finished games and direct messages.

## Run it

You need Docker with Compose.

```sh
cp .env.example .env     # once: set POSTGRES_PASSWORD, and Google if you want it
./play.sh                # starts everything and prints the link for friends
./play.sh stop
```

Nothing starts with the computer. The game only runs between `./play.sh` and `./play.sh stop`.

The link is a free Cloudflare quick tunnel: no account, domain or router setup, and a **new address on every start**. You play at http://localhost:3000; **Copy link for friends** and **Copy invite link** in the app always use the current public address.

Friends on the link type a name and play as guests. Google sign-in only works at `BASE_URL`, because Google requires every address to be registered beforehand. A guest account lives in the browser for that address, so guests start fresh when the link changes.

`docker compose up -d` also opens the public link. To run without it: `docker compose up -d app`. After changing code, add `--build`.

## Google sign-in

1. In the [Google Cloud console](https://console.cloud.google.com/apis/credentials), create a project and configure the OAuth consent screen (External). While it is in testing mode, only the test users you list can sign in.
2. Create an OAuth client ID of type **Web application**.
3. Add the authorized redirect URI `<BASE_URL>/auth/google/callback`, for example `http://localhost:3000/auth/google/callback`.
4. Copy the client ID and secret into `.env` and run `docker compose up -d`.

## A fixed address (optional)

With a domain on Cloudflare you can have an address that never changes, and Google sign-in for everyone.

1. In Cloudflare Zero Trust, create a tunnel, copy its token into `TUNNEL_TOKEN`, and add a public hostname, for example `cards.example.com`, pointing to `http://app:3000`.
2. In `.env`, set `BASE_URL=https://cards.example.com` and `DEV_LOGIN=false`. Add the matching redirect URI in Google.
3. Run `docker compose --profile public up -d app tunnel`.

## Good to know

- Running games and table chat live in memory. Restarting the server ends the current games without scoring them. Accounts, points, finished games and direct messages are kept.
- A player who disconnects keeps their seat and can come back. After two missed turns their hand is played automatically, and if they are still away when the game ends they give up the seat.
- House rules (chopping, burning, instant wins, scoring) are listed under **Rules** in the app and implemented in `backend/src/rules.rs`, `game.rs` and `phom.rs`.
- Back up the database: `docker compose exec db pg_dump -U tienlen tienlen > backup.sql`

## Develop

With Rust, Node and a PostgreSQL database available:

```sh
cd backend
DATABASE_URL=postgres://... BASE_URL=http://localhost:5173 DEV_LOGIN=true cargo run

cd frontend
npm install && npm run dev     # http://localhost:5173
```

Tests:

```sh
cd backend && cargo test       # rules and scoring
node e2e/play.mjs              # full games of every kind against a running server with DEV_LOGIN=true
```
