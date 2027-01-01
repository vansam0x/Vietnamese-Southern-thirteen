//! Google sign-in (authorization code + PKCE) and cookie sessions.

use crate::{db, App};
use axum::{
    extract::{FromRequestParts, Query, State},
    http::{header, request::Parts, HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Form,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};

const SESSION: &str = "session";
const OAUTH: &str = "oauth";
pub const SESSION_DAYS: i64 = 30;

fn random_token() -> String {
    let mut b = [0u8; 32];
    rand::rng().fill_bytes(&mut b);
    B64.encode(b)
}

fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn cookie(app: &App, headers: &HeaderMap, name: &'static str, value: String, path: &'static str, secs: i64) -> Cookie<'static> {
    let mut c = Cookie::new(name, value);
    c.set_path(path);
    c.set_http_only(true);
    c.set_same_site(SameSite::Lax);
    let proto = headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok());
    c.set_secure(app.cfg.base_url.scheme() == "https" || proto == Some("https"));
    c.set_max_age(Some(time::Duration::seconds(secs)));
    c
}

/// Extractor for handlers that require a signed-in user.
pub struct Auth(pub crate::hub::User);

impl FromRequestParts<App> for Auth {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Response> {
        let jar = CookieJar::from_headers(&parts.headers);
        let Some(c) = jar.get(SESSION) else {
            return Err(StatusCode::UNAUTHORIZED.into_response());
        };
        match db::session_user(&app.db, &hash(c.value())).await {
            Ok(Some(u)) => Ok(Auth(u)),
            Ok(None) => Err(StatusCode::UNAUTHORIZED.into_response()),
            Err(e) => Err(crate::api::ApiError::from(e).into_response()),
        }
    }
}

pub async fn google_login(State(app): State<App>, headers: HeaderMap, jar: CookieJar) -> Response {
    let Some(g) = &app.cfg.google else {
        return (StatusCode::NOT_FOUND, "Google sign-in is not configured").into_response();
    };
    let (state, verifier) = (random_token(), random_token());
    let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
    let url = url::Url::parse_with_params(
        "https://accounts.google.com/o/oauth2/v2/auth",
        [
            ("client_id", g.client_id.as_str()),
            ("redirect_uri", app.cfg.redirect_uri().as_str()),
            ("response_type", "code"),
            ("scope", "openid email profile"),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ],
    )
    .expect("static url");
    let jar = jar.add(cookie(&app, &headers, OAUTH, format!("{state}.{verifier}"), "/auth", 600));
    (jar, Redirect::to(url.as_str())).into_response()
}

#[derive(Deserialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
}

#[derive(Deserialize)]
struct Profile {
    sub: String,
    email: Option<String>,
    name: Option<String>,
    picture: Option<String>,
}

pub async fn google_callback(
    State(app): State<App>,
    headers: HeaderMap,
    jar: CookieJar,
    Query(q): Query<Callback>,
) -> Response {
    let saved = jar.get(OAUTH).map(|c| c.value().to_owned());
    let jar = jar.add(cookie(&app, &headers, OAUTH, String::new(), "/auth", 0));
    let fail = |jar: CookieJar| (jar, Redirect::to("/?login=failed")).into_response();
    let (Some(code), Some(state), Some(saved)) = (q.code, q.state, saved) else {
        return fail(jar);
    };
    let Some((_, verifier)) = saved.split_once('.').filter(|(s, _)| *s == state) else {
        return fail(jar);
    };
    let profile = match fetch_profile(&app, &code, verifier).await {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("google sign-in failed: {e:#}");
            return fail(jar);
        }
    };
    let email = profile.email.unwrap_or_default();
    let name = profile.name.unwrap_or_else(|| "Player".into());
    login(&app, &headers, jar, &profile.sub, &email, &name, profile.picture.as_deref()).await
}

async fn fetch_profile(app: &App, code: &str, verifier: &str) -> anyhow::Result<Profile> {
    let g = app.cfg.google.as_ref().ok_or_else(|| anyhow::anyhow!("not configured"))?;
    let token: TokenResponse = app
        .http
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code),
            ("client_id", &g.client_id),
            ("client_secret", &g.client_secret),
            ("redirect_uri", &app.cfg.redirect_uri()),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    // Fetched straight from Google over TLS, so no ID token signature check is needed.
    let profile = app
        .http
        .get("https://openidconnect.googleapis.com/v1/userinfo")
        .bearer_auth(token.access_token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(profile)
}

#[derive(Deserialize)]
pub struct PlayerName {
    name: String,
}

/// Did the request come in through a tunnel or proxy rather than from this machine?
pub fn is_public(headers: &HeaderMap) -> bool {
    ["cf-connecting-ip", "cf-ray", "x-forwarded-for"].iter().any(|h| headers.contains_key(*h))
}

/// Browsers attach cookies to cross-site websockets and form posts, so both check
/// that the page making the request was served from the address it is talking to.
/// Comparing with Host lets the share link change on every start.
pub fn same_origin(app: &App, headers: &HeaderMap) -> bool {
    let get = |h| headers.get(h).and_then(|v| v.to_str().ok());
    let Some(origin) = get(header::ORIGIN) else { return false };
    if origin == app.cfg.base_url.origin().ascii_serialization() {
        return true;
    }
    let authority = origin.strip_prefix("https://").or_else(|| origin.strip_prefix("http://"));
    authority.is_some() && authority == get(header::HOST)
}

/// Local testing only: lets anyone in as anyone, so never through the share link.
pub async fn dev_login(
    State(app): State<App>,
    headers: HeaderMap,
    jar: CookieJar,
    Query(q): Query<PlayerName>,
) -> Response {
    let name: String = q.name.trim().chars().take(24).collect();
    if !app.cfg.dev_login || is_public(&headers) || name.is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }
    login(&app, &headers, jar, &format!("dev:{name}"), "", &name, None).await
}

/// Every guest gets a fresh account that lives as long as the browser's cookie.
pub async fn guest_login(
    State(app): State<App>,
    headers: HeaderMap,
    jar: CookieJar,
    Form(q): Form<PlayerName>,
) -> Response {
    let fail = |why: &str| Redirect::to(&format!("/?login={why}")).into_response();
    if !same_origin(&app, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let name = q.name.trim();
    if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
        return fail("name");
    }
    if app.hub.lock().unwrap().name_in_use(name) {
        return fail("taken");
    }
    if !app.guests.lock().unwrap().allow() {
        return fail("busy");
    }
    login(&app, &headers, jar, &format!("guest:{}", random_token()), "", name, None).await
}

async fn login(
    app: &App,
    headers: &HeaderMap,
    jar: CookieJar,
    sub: &str,
    email: &str,
    name: &str,
    avatar: Option<&str>,
) -> Response {
    let name: String = name.chars().take(24).collect();
    let token = random_token();
    if let Err(e) = db::login(&app.db, sub, email, &name, avatar, &hash(&token)).await {
        return crate::api::ApiError::from(e).into_response();
    }
    let jar = jar.add(cookie(app, headers, SESSION, token, "/", SESSION_DAYS * 86400));
    (jar, Redirect::to("/")).into_response()
}

pub async fn logout(State(app): State<App>, headers: HeaderMap, jar: CookieJar) -> Response {
    if let Some(c) = jar.get(SESSION) {
        if let Err(e) = db::delete_session(&app.db, &hash(c.value())).await {
            return crate::api::ApiError::from(e).into_response();
        }
    }
    (jar.add(cookie(&app, &headers, SESSION, String::new(), "/", 0)), StatusCode::NO_CONTENT).into_response()
}
