use crate::auth::SESSION_DAYS;
use crate::hub::{GameRecord, User};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool, Result};

pub async fn login(
    db: &PgPool,
    sub: &str,
    email: &str,
    name: &str,
    avatar: Option<&str>,
    token_hash: &[u8],
) -> Result<()> {
    let mut tx = db.begin().await?;
    // The display name is only taken from Google once, players may change it later.
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO users (google_sub, email, display_name, avatar_url) VALUES ($1, $2, $3, $4)
         ON CONFLICT (google_sub) DO UPDATE SET email = $2, avatar_url = $4
         RETURNING id",
    )
    .bind(sub)
    .bind(email)
    .bind(name)
    .bind(avatar)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM sessions WHERE expires_at < now()").execute(&mut *tx).await?;
    sqlx::query("INSERT INTO sessions VALUES ($1, $2, now() + make_interval(days => $3))")
        .bind(token_hash)
        .bind(id)
        .bind(SESSION_DAYS as i32)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub async fn session_user(db: &PgPool, token_hash: &[u8]) -> Result<Option<User>> {
    sqlx::query_as(
        "SELECT u.id, display_name AS name, avatar_url AS avatar, points
         FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE token_hash = $1 AND expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn delete_session(db: &PgPool, token_hash: &[u8]) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1").bind(token_hash).execute(db).await?;
    Ok(())
}

pub async fn rename(db: &PgPool, user_id: i64, name: &str) -> Result<()> {
    sqlx::query("UPDATE users SET display_name = $2 WHERE id = $1").bind(user_id).bind(name).execute(db).await?;
    Ok(())
}

pub async fn save_game(db: &PgPool, g: &GameRecord) -> Result<()> {
    let mut tx = db.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO games (room_code, room_name, bet, instant_win, kind) VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(&g.room_code)
    .bind(&g.room_name)
    .bind(g.bet)
    .bind(g.instant)
    .bind(g.kind)
    .fetch_one(&mut *tx)
    .await?;
    for &(user_id, place, cong, delta) in &g.players {
        sqlx::query("INSERT INTO game_players VALUES ($1, $2, $3, $4, $5)")
            .bind(id)
            .bind(user_id)
            .bind(place)
            .bind(cong)
            .bind(delta)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE users SET points = points + $2 WHERE id = $1")
            .bind(user_id)
            .bind(delta)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

#[derive(Serialize, FromRow)]
pub struct Message {
    pub id: i64,
    pub from_id: i64,
    pub to_id: i64,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

/// `None` when the recipient does not exist.
pub async fn add_message(db: &PgPool, from: i64, to: i64, body: &str) -> Result<Option<Message>> {
    sqlx::query_as(
        "INSERT INTO messages (from_id, to_id, body) SELECT $1, id, $3 FROM users WHERE id = $2
         RETURNING id, from_id, to_id, body, created_at",
    )
    .bind(from)
    .bind(to)
    .bind(body)
    .fetch_optional(db)
    .await
}

pub async fn messages(db: &PgPool, me: i64, other: i64) -> Result<Vec<Message>> {
    sqlx::query_as(
        "SELECT * FROM (
            SELECT id, from_id, to_id, body, created_at FROM messages
            WHERE LEAST(from_id, to_id) = LEAST($1, $2) AND GREATEST(from_id, to_id) = GREATEST($1, $2)
            ORDER BY id DESC LIMIT 100) m
         ORDER BY id",
    )
    .bind(me)
    .bind(other)
    .fetch_all(db)
    .await
}

pub async fn mark_read(db: &PgPool, me: i64, other: i64) -> Result<()> {
    sqlx::query("UPDATE messages SET read_at = now() WHERE to_id = $1 AND from_id = $2 AND read_at IS NULL")
        .bind(me)
        .bind(other)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(Serialize, FromRow)]
pub struct Conversation {
    #[sqlx(flatten)]
    #[serde(flatten)]
    user: User,
    last: String,
    last_at: DateTime<Utc>,
    unread: i64,
}

pub async fn conversations(db: &PgPool, me: i64) -> Result<Vec<Conversation>> {
    sqlx::query_as(
        "SELECT u.id, display_name AS name, avatar_url AS avatar, points, body AS last, m.created_at AS last_at,
            (SELECT count(*) FROM messages WHERE to_id = $1 AND from_id = u.id AND read_at IS NULL) AS unread
         FROM (
            SELECT DISTINCT ON (other) other, body, m.created_at FROM (
                SELECT *, CASE WHEN from_id = $1 THEN to_id ELSE from_id END AS other
                FROM messages WHERE from_id = $1 OR to_id = $1) m
            ORDER BY other, id DESC) m
         JOIN users u ON u.id = other
         ORDER BY last_at DESC LIMIT 50",
    )
    .bind(me)
    .fetch_all(db)
    .await
}

#[derive(Serialize, FromRow)]
pub struct Stats {
    #[sqlx(flatten)]
    #[serde(flatten)]
    user: User,
    games: i64,
    first: i64,
    second: i64,
    third: i64,
    /// Only possible with five players.
    fourth: i64,
    /// Last place at tables of any size, burned games included.
    last: i64,
    burned: i64,
}

/// Finishing places per player, best points first. `only` limits it to one player,
/// `kind` to one game.
pub async fn stats(db: &PgPool, only: Option<i64>, kind: Option<&str>) -> Result<Vec<Stats>> {
    sqlx::query_as(
        "SELECT u.id, display_name AS name, avatar_url AS avatar, points,
            count(*) AS games,
            count(*) FILTER (WHERE place = 1) AS first,
            count(*) FILTER (WHERE place = 2 AND place < n AND NOT cong) AS second,
            count(*) FILTER (WHERE place = 3 AND place < n AND NOT cong) AS third,
            count(*) FILTER (WHERE place = 4 AND place < n AND NOT cong) AS fourth,
            count(*) FILTER (WHERE place = n OR cong) AS last,
            count(*) FILTER (WHERE cong) AS burned
         FROM users u
         JOIN game_players p ON p.user_id = u.id
         JOIN LATERAL (SELECT count(*) AS n FROM game_players o WHERE o.game_id = p.game_id) size ON true
         JOIN games ON games.id = p.game_id
         WHERE ($1::bigint IS NULL OR u.id = $1) AND ($2::text IS NULL OR kind = $2)
         GROUP BY u.id ORDER BY points DESC, u.id LIMIT 20",
    )
    .bind(only)
    .bind(kind)
    .fetch_all(db)
    .await
}

#[derive(Serialize, FromRow)]
pub struct Played {
    id: i64,
    room_name: String,
    kind: String,
    ended_at: DateTime<Utc>,
    place: i32,
    cong: bool,
    delta: i64,
    opponents: Vec<String>,
}

pub async fn history(db: &PgPool, me: i64) -> Result<Vec<Played>> {
    sqlx::query_as(
        "SELECT g.id, room_name, kind, ended_at, place, cong, delta,
            ARRAY(SELECT display_name FROM game_players o JOIN users u ON u.id = o.user_id
                  WHERE o.game_id = g.id AND o.user_id <> $1 ORDER BY o.place) AS opponents
         FROM game_players p JOIN games g ON g.id = p.game_id
         WHERE p.user_id = $1 ORDER BY g.id DESC LIMIT 20",
    )
    .bind(me)
    .fetch_all(db)
    .await
}
