CREATE TABLE users (
    id           BIGSERIAL PRIMARY KEY,
    google_sub   TEXT NOT NULL UNIQUE,
    email        TEXT NOT NULL,
    display_name TEXT NOT NULL,
    avatar_url   TEXT,
    points       BIGINT NOT NULL DEFAULT 1000,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Only the SHA-256 of the token is stored, so a leaked database does not leak sessions.
CREATE TABLE sessions (
    token_hash BYTEA PRIMARY KEY,
    user_id    BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE games (
    id          BIGSERIAL PRIMARY KEY,
    room_code   TEXT NOT NULL,
    room_name   TEXT NOT NULL,
    bet         BIGINT NOT NULL,
    instant_win TEXT,
    ended_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE game_players (
    game_id BIGINT NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    place   INT NOT NULL,
    cong    BOOLEAN NOT NULL,
    delta   BIGINT NOT NULL,
    PRIMARY KEY (game_id, user_id)
);
CREATE INDEX game_players_user ON game_players (user_id, game_id DESC);

CREATE TABLE messages (
    id         BIGSERIAL PRIMARY KEY,
    from_id    BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    to_id      BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    body       TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    read_at    TIMESTAMPTZ
);
CREATE INDEX messages_pair ON messages (LEAST(from_id, to_id), GREATEST(from_id, to_id), id DESC);
CREATE INDEX messages_unread ON messages (to_id) WHERE read_at IS NULL;
