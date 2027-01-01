mod api;
mod auth;
mod db;
mod game;
mod hub;
mod phom;
mod rules;
mod table;

use anyhow::{bail, Context, Result};
use axum::{
    extract::Request,
    http::{header, HeaderValue},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
    Router,
};
use sha2::{Digest, Sha256};
use std::{
    env,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;
use tower_http::services::{ServeDir, ServeFile};

pub struct Google {
    pub client_id: String,
    pub client_secret: String,
}

pub struct Config {
    pub base_url: url::Url,
    pub google: Option<Google>,
    pub dev_login: bool,
    /// cloudflared endpoint that reports the quick tunnel's hostname
    pub tunnel_info: Option<String>,
}

impl Config {
    fn from_env() -> Result<Config> {
        let var = |k: &str| env::var(k).ok().filter(|v| !v.is_empty());
        let base_url: url::Url = var("BASE_URL")
            .unwrap_or_else(|| "http://localhost:3000".into())
            .parse()
            .context("BASE_URL is not a valid URL")?;
        let google = match (var("GOOGLE_CLIENT_ID"), var("GOOGLE_CLIENT_SECRET")) {
            (Some(client_id), Some(client_secret)) => Some(Google { client_id, client_secret }),
            (None, None) => None,
            _ => bail!("set both GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET"),
        };
        let dev_login = var("DEV_LOGIN").as_deref() == Some("true");
        if dev_login && !matches!(base_url.host_str(), Some("localhost" | "127.0.0.1")) {
            bail!("DEV_LOGIN lets anyone sign in as anyone, it only works with a localhost BASE_URL");
        }
        Ok(Config { base_url, google, dev_login, tunnel_info: var("TUNNEL_INFO") })
    }

    pub fn redirect_uri(&self) -> String {
        self.base_url.join("/auth/google/callback").expect("valid path").to_string()
    }
}

pub struct Inner {
    pub db: sqlx::PgPool,
    pub http: reqwest::Client,
    pub cfg: Config,
    pub hub: Mutex<hub::Hub>,
    /// Caps how fast strangers with the link can create accounts.
    pub guests: Mutex<api::Limiter>,
}
pub type App = Arc<Inner>;

/// Hashed assets never change; everything else must be revalidated, or browsers
/// keep running an old page after an update.
async fn cache_headers(req: Request, next: Next) -> Response {
    let asset = req.uri().path().starts_with("/assets/");
    let mut res = next.run(req).await;
    let html = res.headers().get(header::CONTENT_TYPE).is_some_and(|t| t.as_bytes().starts_with(b"text/html"));
    let value = if asset && !html { "public, max-age=31536000, immutable" } else { "no-cache" };
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(value));
    res
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();
    let cfg = Config::from_env()?;
    if cfg.google.is_none() {
        tracing::warn!("Google sign-in is off: GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET are not set");
    }
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .connect(&env::var("DATABASE_URL").context("DATABASE_URL is not set")?)
        .await
        .context("connecting to PostgreSQL")?;
    sqlx::migrate!().run(&db).await?;

    let dir = env::var("STATIC_DIR").unwrap_or_else(|_| "../frontend/dist".into());
    // index.html names the hashed bundles, so its content identifies the build.
    let index = std::fs::read(format!("{dir}/index.html")).unwrap_or_default();
    let web_version: String = Sha256::digest(&index)[..8].iter().map(|b| format!("{b:02x}")).collect();

    let (jobs, mut results) = mpsc::unbounded_channel::<hub::GameRecord>();
    let app: App = Arc::new(Inner {
        db: db.clone(),
        http: reqwest::Client::builder().timeout(Duration::from_secs(10)).build()?,
        cfg,
        guests: Mutex::new(api::Limiter::new(20.0, 0.2)),
        hub: Mutex::new(hub::Hub::new(jobs, web_version)),
    });

    tokio::spawn(async move {
        while let Some(game) = results.recv().await {
            for attempt in 1..=5 {
                match db::save_game(&db, &game).await {
                    Ok(()) => break,
                    Err(e) => tracing::error!("saving game in room {} (attempt {attempt}): {e}", game.room_code),
                }
                tokio::time::sleep(Duration::from_secs(attempt)).await;
            }
        }
    });
    let ticking = app.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(Duration::from_millis(250));
        loop {
            every.tick().await;
            ticking.hub.lock().unwrap().tick();
        }
    });

    let router = Router::new()
        .route("/api/health", get(api::health))
        .route("/api/config", get(api::config))
        .route("/api/me", get(api::me).patch(api::rename))
        .route("/api/logout", post(auth::logout))
        .route("/api/leaderboard", get(api::leaderboard))
        .route("/api/stats", get(api::my_stats))
        .route("/api/history", get(api::history))
        .route("/api/conversations", get(api::conversations))
        .route("/api/messages/{user}", get(api::messages))
        .route("/api/messages/{user}/read", post(api::mark_read))
        .route("/auth/google/login", get(auth::google_login))
        .route("/auth/google/callback", get(auth::google_callback))
        .route("/auth/guest", post(auth::guest_login))
        .route("/auth/dev", get(auth::dev_login))
        .route("/ws", get(api::ws))
        // Unknown paths get the app shell so /room/CODE links work.
        .fallback_service(ServeDir::new(&dir).fallback(ServeFile::new(format!("{dir}/index.html"))))
        .layer(middleware::from_fn(cache_headers))
        .with_state(app);

    let port = env::var("PORT").unwrap_or_else(|_| "3000".into());
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    tracing::info!("listening on port {port}");
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        r = async { axum::serve(listener, router).await } => r?,
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    Ok(())
}
