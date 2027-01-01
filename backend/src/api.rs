//! REST endpoints and the websocket.

use crate::{
    auth::{is_public, same_origin, Auth},
    db,
    hub::{ClientMsg, User},
    table::Kind,
    App,
};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub struct ApiError(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for ApiError {
    fn from(e: E) -> Self {
        ApiError(e.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        tracing::error!("{:#}", self.0);
        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
}

type Api<T> = Result<Json<T>, ApiError>;

pub async fn health(State(app): State<App>) -> Result<&'static str, ApiError> {
    sqlx::query("SELECT 1").execute(&app.db).await?;
    Ok("ok")
}

pub async fn config(State(app): State<App>, headers: HeaderMap) -> Json<Value> {
    // Google only accepts the registered address, so a share link offers guest entry instead.
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    let at_base = host == Some(app.cfg.base_url.authority());
    Json(json!({
        "google": app.cfg.google.is_some() && at_base,
        "dev_login": app.cfg.dev_login && !is_public(&headers),
        "public_url": public_url(&app).await,
    }))
}

/// The address friends can open: the quick tunnel's current one, or BASE_URL when that is public.
async fn public_url(app: &App) -> Option<String> {
    #[derive(Deserialize)]
    struct Tunnel {
        hostname: String,
    }
    if app.cfg.base_url.scheme() == "https" {
        return Some(app.cfg.base_url.origin().ascii_serialization());
    }
    let url = app.cfg.tunnel_info.as_ref()?;
    let answer = app.http.get(url).timeout(Duration::from_secs(1)).send().await.ok()?;
    let tunnel: Tunnel = answer.json().await.ok()?;
    (!tunnel.hostname.is_empty()).then(|| format!("https://{}", tunnel.hostname))
}

pub async fn me(Auth(user): Auth) -> Json<User> {
    Json(user)
}

#[derive(Deserialize)]
pub struct Rename {
    name: String,
}

pub async fn rename(State(app): State<App>, Auth(user): Auth, Json(r): Json<Rename>) -> Result<Response, ApiError> {
    let name = r.name.trim();
    if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
        return Ok((StatusCode::BAD_REQUEST, "Names must be 1 to 24 characters").into_response());
    }
    db::rename(&app.db, user.id, name).await?;
    app.hub.lock().unwrap().rename(user.id, name);
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
pub struct Filter {
    game: Option<Kind>,
}

pub async fn leaderboard(State(app): State<App>, _: Auth, Query(f): Query<Filter>) -> Api<Vec<db::Stats>> {
    Ok(Json(db::stats(&app.db, None, f.game.map(Kind::id)).await?))
}

/// Empty until the player has finished a game.
pub async fn my_stats(State(app): State<App>, Auth(user): Auth) -> Api<Vec<db::Stats>> {
    Ok(Json(db::stats(&app.db, Some(user.id), None).await?))
}

pub async fn history(State(app): State<App>, Auth(user): Auth) -> Api<Vec<db::Played>> {
    Ok(Json(db::history(&app.db, user.id).await?))
}

pub async fn conversations(State(app): State<App>, Auth(user): Auth) -> Api<Vec<db::Conversation>> {
    Ok(Json(db::conversations(&app.db, user.id).await?))
}

pub async fn messages(State(app): State<App>, Auth(user): Auth, Path(other): Path<i64>) -> Api<Vec<db::Message>> {
    Ok(Json(db::messages(&app.db, user.id, other).await?))
}

pub async fn mark_read(
    State(app): State<App>,
    Auth(user): Auth,
    Path(other): Path<i64>,
) -> Result<StatusCode, ApiError> {
    db::mark_read(&app.db, user.id, other).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn ws(State(app): State<App>, Auth(user): Auth, headers: HeaderMap, up: WebSocketUpgrade) -> Response {
    if !same_origin(&app, &headers) {
        tracing::warn!("websocket refused: origin {:?}", headers.get(header::ORIGIN));
        return StatusCode::FORBIDDEN.into_response();
    }
    up.max_message_size(8 * 1024).on_upgrade(move |socket| serve(app, user, socket))
}

/// Token bucket.
pub struct Limiter {
    tokens: f64,
    max: f64,
    per_sec: f64,
    last: Instant,
}

impl Limiter {
    pub fn new(max: f64, per_sec: f64) -> Self {
        Limiter { tokens: max, max, per_sec, last: Instant::now() }
    }
    pub fn allow(&mut self) -> bool {
        let now = Instant::now();
        self.tokens = (self.tokens + (now - self.last).as_secs_f64() * self.per_sec).min(self.max);
        self.last = now;
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

async fn serve(app: App, user: User, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::channel::<String>(256);
    let id = app.hub.lock().unwrap().connect(user.clone(), tx.clone());
    let mut ping = tokio::time::interval(Duration::from_secs(20));
    let mut last_seen = Instant::now();
    let mut commands = Limiter::new(30.0, 10.0);
    let mut talk = Limiter::new(5.0, 1.0);
    loop {
        tokio::select! {
            out = rx.recv() => {
                let Some(text) = out else { break };
                let sent = tokio::time::timeout(Duration::from_secs(10), sink.send(Message::Text(text.into()))).await;
                if !matches!(sent, Ok(Ok(()))) { break }
            }
            _ = ping.tick() => {
                if last_seen.elapsed() > Duration::from_secs(50) { break }
                let sent = tokio::time::timeout(Duration::from_secs(10), sink.send(Message::Ping(Default::default()))).await;
                if !matches!(sent, Ok(Ok(()))) { break }
            }
            msg = stream.next() => {
                let Some(Ok(msg)) = msg else { break };
                last_seen = Instant::now();
                let text = match msg {
                    Message::Text(t) => t,
                    Message::Close(_) => break,
                    _ => continue,
                };
                let error = |text: &str| { let _ = tx.try_send(json!({"type": "error", "text": text}).to_string()); };
                if !commands.allow() { error("Slow down a little"); continue }
                let Ok(msg) = serde_json::from_str::<ClientMsg>(&text) else { error("Request not understood"); continue };
                let talking = matches!(msg, ClientMsg::Chat { .. } | ClientMsg::Dm { .. } | ClientMsg::Invite { .. });
                if talking && !talk.allow() { error("You are sending messages too fast"); continue }
                match msg {
                    ClientMsg::Dm { to, text } => {
                        if let Err(e) = direct_message(&app, &user, to, &text).await { error(e) }
                    }
                    msg => app.hub.lock().unwrap().handle(id, msg),
                }
            }
        }
    }
    app.hub.lock().unwrap().disconnect(id);
}

async fn direct_message(app: &App, user: &User, to: i64, text: &str) -> Result<(), &'static str> {
    let text: String = text.trim().chars().take(1000).collect();
    if text.is_empty() || to == user.id {
        return Ok(());
    }
    let saved = db::add_message(&app.db, user.id, to, &text).await.map_err(|e| {
        tracing::error!("saving message: {e}");
        "Message not sent, try again"
    })?;
    let msg = json!({"type": "dm", "from": user, "message": saved.ok_or("That player does not exist")?});
    let hub = app.hub.lock().unwrap();
    hub.send_user(to, &msg);
    hub.send_user(user.id, &msg);
    Ok(())
}
