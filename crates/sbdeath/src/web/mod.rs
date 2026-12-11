//! `sbdeath web` — painel de gerenciamento pelo navegador, para servidores.
//!
//! Um servidor HTTP com a interface embutida (HTML/CSS/JS no binário) e o
//! mesmo agendador do app desktop: num servidor sem interface gráfica, este
//! processo é quem mantém os repositórios sincronizados. Usa o mesmo banco do
//! app e do CLI, então os três podem rodar juntos (as sincronizações são
//! reservadas no banco).
//!
//! Segurança (veja também `auth.rs`):
//! - Escuta em 127.0.0.1 por padrão; expor na rede exige `--host`.
//! - Primeiro acesso protegido por um código mostrado no terminal.
//! - Toda requisição que altera algo exige o cabeçalho `X-SBD-Request` e, se
//!   o navegador mandar `Origin`, que ela seja a própria página (CSRF).
//! - No modo sem senha, só aceita `Host` que seja IP ou `localhost` (ou os
//!   nomes de `--allowed-host`), contra DNS rebinding.

pub mod auth;

use std::{
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::{Arc, RwLock},
    time::Duration,
};

use axum::{
    body::Body,
    extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, Request, State},
    http::{header, request::Parts, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use sbd_core::{
    db::{self, Db},
    git, i18n, remote,
    service::{self, CreateRepo, UpdateRepo},
    store::{Repo, Status},
    t,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::Semaphore;

use auth::{AuthConfig, Mode};

const COOKIE: &str = "sbd_session";
const CSRF_HEADER: &str = "x-sbd-request";
const SCHEDULER_TICK: Duration = Duration::from_secs(10);
const BODY_LIMIT: usize = 64 * 1024;

const INDEX_HTML: &str = include_str!("assets/index.html");
const APP_JS: &str = include_str!("assets/app.js");
const APP_CSS: &str = include_str!("assets/app.css");
const FAVICON: &str = include_str!("assets/favicon.svg");

pub struct Options {
    pub host: String,
    pub port: u16,
    pub scheduler: bool,
    pub allowed_hosts: Vec<String>,
    pub trust_proxy: bool,
    pub secure_cookie: bool,
}

struct AppState {
    db: Db,
    data_dir: PathBuf,
    default_repos_dir: PathBuf,
    owner: String,
    opts: Options,
    sessions: auth::Sessions,
    limiter: auth::Limiter,
    /// Limita quantos hashes Argon2 rodam ao mesmo tempo (cada um usa ~19 MiB e CPU).
    hash_slots: Semaphore,
    /// Hash de uma senha qualquer: o login com usuário errado gasta o mesmo tempo.
    dummy_hash: String,
    git_version: RwLock<Option<String>>,
    /// Serializa as gravações do arquivo de credenciais.
    auth_write: tokio::sync::Mutex<()>,
}

type St = Arc<AppState>;

// ───────────────────────── erros ─────────────────────────

struct ApiError(StatusCode, String);

impl ApiError {
    fn new(code: StatusCode, msg: impl Into<String>) -> Self {
        ApiError(code, msg.into())
    }
    fn bad(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, msg)
    }
}

impl From<String> for ApiError {
    fn from(e: String) -> Self {
        ApiError::bad(e)
    }
}

impl From<db::Error> for ApiError {
    fn from(e: db::Error) -> Self {
        ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.0)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

type ApiResult<T = Json<Value>> = Result<T, ApiError>;

// ───────────────────────── início ─────────────────────────

pub async fn serve(db: Db, data_dir: PathBuf, default_repos_dir: PathBuf, opts: Options) -> Result<(), String> {
    // Credenciais corrompidas: melhor não subir do que subir aberto.
    let cfg = auth::load(&data_dir)?;
    let setup_code = if cfg.is_none() { Some(auth::ensure_setup_code(&data_dir)?) } else { None };

    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((opts.host.as_str(), opts.port))
        .await
        .map_err(|e| t!("web.err.bad_address", address = format!("{}:{}", opts.host, opts.port), error = e))?
        .collect();
    let addr = *addrs.first().ok_or_else(|| t!("web.err.bad_address", address = format!("{}:{}", opts.host, opts.port), error = "-"))?;
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| t!("web.err.listen", address = addr, error = e))?;
    let local = listener.local_addr().map_err(|e| e.to_string())?;
    let loopback = local.ip().is_loopback();

    let git_version = git::check().await;
    let dummy_hash = tokio::task::spawn_blocking(|| auth::hash_password(&auth::random_hex(16)))
        .await
        .map_err(|e| e.to_string())??;

    let state = Arc::new(AppState {
        db,
        data_dir,
        default_repos_dir,
        owner: service::new_owner("web"),
        sessions: auth::Sessions::default(),
        limiter: auth::Limiter::default(),
        hash_slots: Semaphore::new(2),
        dummy_hash,
        git_version: RwLock::new(git_version.clone()),
        auth_write: tokio::sync::Mutex::new(()),
        opts,
    });

    print_banner(&state, local, loopback, cfg.as_ref(), setup_code.as_deref(), git_version.as_deref());

    if state.opts.scheduler {
        tokio::spawn(scheduler(state.clone()));
    }

    let app = router(state.clone());
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|e| t!("web.err.server", error = e))?;
    println!("{}", t!("web.banner.stopped"));
    Ok(())
}

fn print_banner(st: &AppState, local: SocketAddr, loopback: bool, cfg: Option<&AuthConfig>, code: Option<&str>, git: Option<&str>) {
    let shown_host = if local.ip().is_unspecified() { t!("web.banner.server_ip") } else { fmt_host(local.ip()) };
    let url = format!("{}://{shown_host}:{}", if st.opts.secure_cookie { "https" } else { "http" }, local.port());
    let reach = if loopback { t!("web.banner.local_only") } else { t!("web.banner.network") };
    let scheduler = if st.opts.scheduler { t!("web.banner.scheduler_on") } else { t!("web.banner.scheduler_off") };
    let git = git.map(str::to_string).unwrap_or_else(|| t!("web.banner.git_missing"));
    println!("{}", t!("web.banner.title", version = env!("CARGO_PKG_VERSION")));
    println!(
        "{}",
        crate::fmt::kv(&[
            (t!("web.banner.address"), url),
            (t!("web.banner.listening"), format!("{local} ({reach})")),
            (t!("web.banner.scheduler"), scheduler),
            ("Git".to_string(), git),
            (t!("cli.config.data_dir"), st.data_dir.display().to_string()),
        ])
    );
    match (cfg, code) {
        (None, Some(code)) => {
            println!();
            println!("  {}", t!("web.banner.first_access"));
            println!("  {}", t!("web.banner.setup_code", code = code));
            println!("  {}", t!("web.banner.code_file", path = auth::code_path(&st.data_dir).display()));
        }
        (Some(c), _) if c.mode == Mode::Open => {
            println!();
            println!("  ⚠ {}", t!("web.banner.open_warning"));
            if !loopback {
                println!("    {}", t!("web.banner.open_network"));
            }
        }
        _ => {}
    }
    if !loopback && !st.opts.secure_cookie {
        println!();
        println!("  {}", t!("web.banner.https_tip"));
    }
    println!();
    println!("{}", t!("web.banner.stop_hint"));
}

fn fmt_host(ip: IpAddr) -> String {
    match ip {
        IpAddr::V6(v6) => format!("[{v6}]"),
        IpAddr::V4(v4) => v4.to_string(),
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
}

fn router(state: St) -> Router {
    let api = Router::new()
        .route("/i18n", get(i18n_texts))
        .route("/auth/status", get(auth_status))
        .route("/auth/setup", post(auth_setup))
        .route("/auth/login", post(auth_login))
        .route("/auth/logout", post(auth_logout))
        .route("/auth/change", post(auth_change))
        .route("/snapshot", get(snapshot))
        .route("/activity", get(activity))
        .route("/inspect", post(inspect))
        .route("/repos", post(create_repo))
        .route("/repos/{id}", axum::routing::patch(update_repo).delete(delete_repo))
        .route("/repos/{id}/sync", post(sync_repo))
        .route("/sync-all", post(sync_all))
        .route("/settings", axum::routing::put(put_settings))
        .route("/git/check", post(git_check))
        .fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, t!("web.err.no_route")) });

    Router::new()
        .route("/", get(index_html))
        .route("/assets/app.js", get(|| async { asset(APP_JS, "text/javascript; charset=utf-8") }))
        .route("/assets/app.css", get(|| async { asset(APP_CSS, "text/css; charset=utf-8") }))
        .route("/favicon.svg", get(|| async { asset(FAVICON, "image/svg+xml") }))
        .nest("/api", api)
        .fallback(|| async { (StatusCode::NOT_FOUND, t!("web.err.not_found")) })
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .layer(middleware::map_response(security_headers))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .with_state(state)
}

/// A página inicial no idioma atual: `lang` do HTML e os textos de antes do JavaScript carregar.
async fn index_html() -> Response {
    let lang = i18n::current();
    let html = INDEX_HTML
        .replace("{{lang}}", lang.iso)
        .replace("{{loading}}", &escape_html(&t!("web.loading")))
        .replace("{{noscript}}", &escape_html(&t!("web.noscript")));
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], html).into_response()
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// O idioma escolhido pode mudar a qualquer momento (pelo app, pelo `sbdeath lang`
/// ou pelas Configurações do painel): relê a configuração a cada requisição.
async fn sync_language(st: &AppState) {
    if let Ok(s) = st.db.call(|c| db::settings(c)).await {
        i18n::apply(s.language.as_deref());
    }
}

/// Os textos do painel no idioma atual (público: a tela de login também usa).
async fn i18n_texts(State(st): State<St>) -> ApiResult {
    let preference = st.db.call(|c| db::settings(c)).await?.language;
    let lang = i18n::current();
    Ok(Json(json!({
        "code": lang.code,
        "iso": lang.iso,
        "datetime_format": lang.datetime_format,
        "preference": preference.unwrap_or_else(|| i18n::AUTO.to_string()),
        "system": i18n::system_language().name,
        "languages": i18n::LANGUAGES.iter().map(|l| json!({ "code": l.code, "name": l.name })).collect::<Vec<_>>(),
        "texts": i18n::export(lang, &["cli.", "db.", "autostart."]),
    })))
}

fn asset(body: &'static str, content_type: &'static str) -> Response {
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

// ───────────────────────── middlewares ─────────────────────────

async fn security_headers(mut res: Response) -> Response {
    let h = res.headers_mut();
    let set = |h: &mut HeaderMap, k: &'static str, v: &'static str| {
        h.insert(k, HeaderValue::from_static(v));
    };
    set(
        h,
        "content-security-policy",
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; \
         base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
    );
    set(h, "x-content-type-options", "nosniff");
    set(h, "x-frame-options", "DENY");
    set(h, "referrer-policy", "no-referrer");
    set(h, "cross-origin-opener-policy", "same-origin");
    set(h, "cross-origin-resource-policy", "same-origin");
    set(h, "permissions-policy", "camera=(), microphone=(), geolocation=(), interest-cohort=()");
    if !h.contains_key(header::CACHE_CONTROL) {
        set(h, "cache-control", "no-store");
    }
    res
}

/// Host sem a porta (`[::1]:80` → `::1`, `exemplo.com:7878` → `exemplo.com`).
fn host_name(host: &str) -> String {
    let host = host.trim();
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else if host.matches(':').count() == 1 {
        host.split(':').next().unwrap_or("")
    } else {
        host
    };
    name.trim_end_matches('.').to_ascii_lowercase()
}

/// Checagens que valem para todas as rotas: Host (modo sem senha) e CSRF.
async fn guard(State(st): State<St>, req: Request, next: Next) -> Response {
    sync_language(&st).await;
    let headers = req.headers();
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();

    // DNS rebinding: um site malicioso pode apontar o próprio domínio para este
    // IP. Sem senha nada mais o impediria, então só aceita nomes conhecidos.
    let open = matches!(auth::load(&st.data_dir), Ok(Some(ref c)) if c.mode == Mode::Open);
    if open && !host_allowed(&st, &host) {
        return (
            StatusCode::MISDIRECTED_REQUEST,
            t!("web.err.host_not_allowed", host = host_name(&host)),
        )
            .into_response();
    }

    let unsafe_method = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if unsafe_method {
        // Um cabeçalho próprio obriga um preflight CORS, que este servidor nunca aprova.
        if headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok()) != Some("1") {
            return ApiError::new(StatusCode::FORBIDDEN, t!("web.err.csrf_header")).into_response();
        }
        if let Some(origin) = headers.get(header::ORIGIN) {
            let origin = origin.to_str().unwrap_or("");
            let origin_host = origin.split_once("://").map(|(_, h)| h).unwrap_or("");
            if origin == "null" || !origin_host.eq_ignore_ascii_case(&host) {
                return ApiError::new(StatusCode::FORBIDDEN, t!("web.err.origin")).into_response();
            }
        }
    } else if *req.method() == Method::OPTIONS {
        return StatusCode::NO_CONTENT.into_response();
    }
    next.run(req).await
}

fn host_allowed(st: &AppState, host: &str) -> bool {
    let name = host_name(host);
    if name.is_empty() {
        return false;
    }
    name == "localhost"
        || name.ends_with(".localhost")
        || name.parse::<IpAddr>().is_ok()
        || st.opts.allowed_hosts.iter().any(|h| h.trim().trim_end_matches('.').eq_ignore_ascii_case(&name))
}

fn client_ip(st: &AppState, parts_headers: &HeaderMap, connect: Option<SocketAddr>) -> IpAddr {
    if st.opts.trust_proxy {
        // O proxy acrescenta o IP de quem falou com ele no fim da lista.
        if let Some(ip) = parts_headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .and_then(|v| v.trim().parse::<IpAddr>().ok())
        {
            return ip;
        }
    }
    connect.map(|a| a.ip()).unwrap_or(IpAddr::from([0, 0, 0, 0]))
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == COOKIE && v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())).then(|| v.to_string())
    })
}

fn session_cookie(st: &AppState, token: &str) -> HeaderValue {
    let secure = if st.opts.secure_cookie { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{secure}",
        auth::SESSION_IDLE.as_secs()
    ))
    .expect("cookie válido")
}

fn clear_cookie(st: &AppState) -> HeaderValue {
    let secure = if st.opts.secure_cookie { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{secure}")).expect("cookie válido")
}

// ───────────────────────── autenticação ─────────────────────────

/// Extrator: só deixa passar quem está autenticado (ou se o modo é sem senha).
struct Authed {
    username: Option<String>,
    mode: Mode,
}

impl FromRequestParts<St> for Authed {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, st: &St) -> Result<Self, Self::Rejection> {
        let cfg = auth::load(&st.data_dir).map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?;
        let Some(cfg) = cfg else {
            return Err(ApiError::new(StatusCode::UNAUTHORIZED, t!("web.err.setup_first")));
        };
        if cfg.mode == Mode::Open {
            return Ok(Authed { username: None, mode: Mode::Open });
        }
        let token = session_token(&parts.headers).ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, t!("web.err.login")))?;
        match st.sessions.check(&token, &cfg.generation) {
            Some(username) => Ok(Authed { username, mode: Mode::Password }),
            None => Err(ApiError::new(StatusCode::UNAUTHORIZED, t!("web.err.session_expired"))),
        }
    }
}

fn connect_addr(parts: &axum::http::Extensions) -> Option<SocketAddr> {
    parts.get::<ConnectInfo<SocketAddr>>().map(|c| c.0)
}

async fn auth_status(State(st): State<St>, headers: HeaderMap) -> ApiResult {
    let cfg = auth::load(&st.data_dir).map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let (configured, mode, authenticated, username) = match &cfg {
        None => (false, None, false, None),
        Some(c) if c.mode == Mode::Open => (true, Some(Mode::Open), true, None),
        Some(c) => {
            let user = session_token(&headers).and_then(|t| st.sessions.check(&t, &c.generation));
            (true, Some(Mode::Password), user.is_some(), user.flatten())
        }
    };
    Ok(Json(json!({
        "configured": configured,
        "mode": mode,
        "authenticated": authenticated,
        "username": username,
        "version": env!("CARGO_PKG_VERSION"),
    })))
}

#[derive(Deserialize)]
struct SetupBody {
    code: String,
    mode: Mode,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    accept_risk: bool,
}

/// Valida usuário/senha (modo com senha) ou o aceite do risco (modo sem senha).
fn checked_credentials(
    mode: Mode,
    username: Option<String>,
    password: Option<String>,
    accept_risk: bool,
) -> Result<(Option<String>, Option<String>), ApiError> {
    match mode {
        Mode::Password => {
            let u = auth::validate_username(username.as_deref().unwrap_or(""))?;
            let p = password.unwrap_or_default();
            auth::validate_password(&p)?;
            Ok((Some(u), Some(p)))
        }
        Mode::Open => {
            if !accept_risk {
                return Err(ApiError::bad(t!("web.err.accept_risk")));
            }
            Ok((None, None))
        }
    }
}

async fn build_config(st: &AppState, mode: Mode, username: Option<String>, password: Option<String>) -> Result<AuthConfig, ApiError> {
    let _slot = st.hash_slots.acquire().await.map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    tokio::task::spawn_blocking(move || auth::new_config(mode, username, password.as_deref()))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e))
}

/// Respostas de login/configuração: JSON + cookie de sessão (se houver).
fn with_cookie(body: Value, cookie: Option<HeaderValue>) -> Response {
    let mut res = Json(body).into_response();
    if let Some(c) = cookie {
        res.headers_mut().insert(header::SET_COOKIE, c);
    }
    res
}

async fn auth_setup(State(st): State<St>, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    let ip = client_ip(&st, &parts.headers, connect_addr(&parts.extensions));
    let body: SetupBody = json_body(&parts.headers, body).await?;

    let _w = st.auth_write.lock().await;
    if auth::load(&st.data_dir).map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?.is_some() {
        return Err(ApiError::new(StatusCode::CONFLICT, t!("web.err.already_configured")));
    }
    if let Err(secs) = st.limiter.check(ip) {
        return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, t!("web.err.too_many", seconds = secs)));
    }
    let expected = auth::read_setup_code(&st.data_dir)
        .ok_or_else(|| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, t!("web.err.code_missing")))?;
    if !auth::ct_eq(auth::normalize_code(&body.code).as_bytes(), auth::normalize_code(&expected).as_bytes()) {
        st.limiter.fail(ip);
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, t!("web.err.code_invalid")));
    }
    let (username, password) = checked_credentials(body.mode, body.username, body.password, body.accept_risk)?;
    let cfg = build_config(&st, body.mode, username.clone(), password).await?;
    auth::save(&st.data_dir, &cfg).map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let _ = std::fs::remove_file(auth::code_path(&st.data_dir));
    st.limiter.success(ip);
    st.sessions.clear();
    let mode = if cfg.mode == Mode::Open { t!("web.log.mode_open") } else { t!("web.log.mode_password") };
    eprintln!("[web] {}", t!("web.log.configured", mode = mode, ip = ip));

    let cookie = (cfg.mode == Mode::Password).then(|| session_cookie(&st, &st.sessions.create(&cfg.generation, username)));
    Ok(with_cookie(json!({ "ok": true, "mode": cfg.mode }), cookie))
}

#[derive(Deserialize)]
struct LoginBody {
    username: String,
    password: String,
}

async fn auth_login(State(st): State<St>, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    let ip = client_ip(&st, &parts.headers, connect_addr(&parts.extensions));
    let body: LoginBody = json_body(&parts.headers, body).await?;

    let cfg = auth::load(&st.data_dir)
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| ApiError::new(StatusCode::CONFLICT, t!("web.err.not_configured")))?;
    if cfg.mode == Mode::Open {
        return Ok(with_cookie(json!({ "ok": true, "mode": Mode::Open }), None));
    }
    if let Err(secs) = st.limiter.check(ip) {
        return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, t!("web.err.too_many", seconds = secs)));
    }
    let ok = verify_user(&st, &cfg, &body.username, &body.password).await?;
    if !ok {
        st.limiter.fail(ip);
        eprintln!("[web] {}", t!("web.log.login_refused", user = sanitize_log(&body.username), ip = ip));
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, t!("web.err.wrong_login")));
    }
    st.limiter.success(ip);
    let token = st.sessions.create(&cfg.generation, cfg.username.clone());
    Ok(with_cookie(json!({ "ok": true, "mode": Mode::Password }), Some(session_cookie(&st, &token))))
}

/// Confere usuário e senha gastando sempre um hash (usuário errado não responde mais rápido).
async fn verify_user(st: &AppState, cfg: &AuthConfig, username: &str, password: &str) -> Result<bool, ApiError> {
    if password.len() > auth::MAX_PASSWORD || username.len() > auth::MAX_USERNAME * 4 {
        return Ok(false);
    }
    let expected_user = cfg.username.clone().unwrap_or_default();
    let user_ok = auth::ct_eq(username.trim().as_bytes(), expected_user.as_bytes());
    let hash = if user_ok { cfg.password_hash.clone().unwrap_or_default() } else { st.dummy_hash.clone() };
    let password = password.to_string();
    let _slot = st.hash_slots.acquire().await.map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let pass_ok = tokio::task::spawn_blocking(move || auth::verify_password(&password, &hash))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(user_ok && pass_ok)
}

fn sanitize_log(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(64).collect()
}

async fn auth_logout(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Some(t) = session_token(&headers) {
        st.sessions.remove(&t);
    }
    with_cookie(json!({ "ok": true }), Some(clear_cookie(&st)))
}

#[derive(Deserialize)]
struct ChangeBody {
    mode: Mode,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    current_password: Option<String>,
    #[serde(default)]
    accept_risk: bool,
}

async fn auth_change(State(st): State<St>, req: Request) -> Result<Response, ApiError> {
    let (mut parts, body) = req.into_parts();
    let me = Authed::from_request_parts(&mut parts, &st).await?;
    let ip = client_ip(&st, &parts.headers, connect_addr(&parts.extensions));
    let body: ChangeBody = json_body(&parts.headers, body).await?;

    let _w = st.auth_write.lock().await;
    let current = auth::load(&st.data_dir)
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| ApiError::new(StatusCode::CONFLICT, t!("web.err.not_configured")))?;

    // Com senha, alterar o acesso exige a senha atual (sessão roubada não basta).
    if current.mode == Mode::Password {
        if let Err(secs) = st.limiter.check(ip) {
            return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, t!("web.err.too_many", seconds = secs)));
        }
        let user = current.username.clone().unwrap_or_default();
        if !verify_user(&st, &current, &user, body.current_password.as_deref().unwrap_or("")).await? {
            st.limiter.fail(ip);
            return Err(ApiError::new(StatusCode::UNAUTHORIZED, t!("web.err.wrong_current")));
        }
        st.limiter.success(ip);
    }

    let (username, password) = checked_credentials(body.mode, body.username, body.password, body.accept_risk)?;
    let cfg = build_config(&st, body.mode, username.clone(), password).await?;
    auth::save(&st.data_dir, &cfg).map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    st.sessions.clear();
    let mode = if cfg.mode == Mode::Open { t!("web.log.mode_open").to_uppercase() } else { t!("web.log.mode_password") };
    let by = me.username.as_deref().map(sanitize_log).unwrap_or_else(|| if me.mode == Mode::Open { t!("web.log.mode_open") } else { "?".into() });
    eprintln!("[web] {}", t!("web.log.changed", mode = mode, user = by, ip = ip));
    let cookie = match cfg.mode {
        Mode::Password => Some(session_cookie(&st, &st.sessions.create(&cfg.generation, username))),
        Mode::Open => Some(clear_cookie(&st)),
    };
    Ok(with_cookie(json!({ "ok": true, "mode": cfg.mode }), cookie))
}

/// Lê o corpo JSON (o `Json` do axum exige `Content-Type: application/json`).
async fn json_body<T: serde::de::DeserializeOwned>(headers: &HeaderMap, body: Body) -> Result<T, ApiError> {
    let ct = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !ct.starts_with("application/json") {
        return Err(ApiError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, t!("web.err.content_type")));
    }
    let bytes = axum::body::to_bytes(body, BODY_LIMIT).await.map_err(|_| ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, t!("web.err.too_large")))?;
    serde_json::from_slice(&bytes).map_err(|e| ApiError::bad(t!("web.err.bad_json", error = e)))
}

// ───────────────────────── dados ─────────────────────────

fn health(r: &Repo) -> &'static str {
    crate::fmt::health(r).0
}

fn repo_json(r: &Repo) -> Value {
    let mut v = serde_json::to_value(r).unwrap_or(Value::Null);
    v["health"] = json!(health(r));
    // Origem como na interface desktop (ui::source): provedor e rótulo `host/caminho`.
    let parsed = remote::parse(r.url.trim());
    let (provider, provider_label) = remote::provider_for(parsed.host.as_deref());
    let path = parsed.path.unwrap_or_else(|| r.url.clone());
    let label = match parsed.host {
        Some(h) => format!("{h}/{path}"),
        None => path,
    };
    v["source"] = json!({ "provider": provider, "provider_label": provider_label, "label": label });
    v
}

async fn snapshot(State(st): State<St>, me: Authed) -> ApiResult {
    let repos = service::list_repos(&st.db).await?;
    let activity = st.db.call(|c| db::query_activity(c, None, None, 100)).await?;
    let settings = st.db.call(|c| db::settings(c)).await?;
    let repos_dir = service::repos_dir(&st.db, &st.default_repos_dir).await?;
    let git = st.git_version.read().map(|g| g.clone()).unwrap_or(None);
    Ok(Json(json!({
        "repos": repos.iter().map(repo_json).collect::<Vec<_>>(),
        "activity": crate::events_json(&activity),
        "language": {
            "code": i18n::current().code,
            "preference": settings.language.clone().unwrap_or_else(|| i18n::AUTO.to_string()),
        },
        "settings": {
            "repos_dir": repos_dir,
            "default_repos_dir": st.default_repos_dir,
            "repos_dir_is_default": settings.repos_dir.is_none(),
            "data_dir": st.data_dir,
        },
        "server": {
            "version": env!("CARGO_PKG_VERSION"),
            "git": git,
            "scheduler": st.opts.scheduler,
            "now": Utc::now(),
        },
        "auth": { "mode": me.mode, "username": me.username },
    })))
}

#[derive(Deserialize)]
struct ActivityQuery {
    repo: Option<String>,
    limit: Option<usize>,
}

async fn activity(State(st): State<St>, _me: Authed, Query(q): Query<ActivityQuery>) -> ApiResult {
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let events = st.db.call(move |c| db::query_activity(c, q.repo.as_deref(), None, limit)).await?;
    Ok(Json(crate::events_json(&events)))
}

#[derive(Deserialize)]
struct InspectBody {
    url: String,
}

async fn inspect(State(st): State<St>, _me: Authed, Json(b): Json<InspectBody>) -> ApiResult {
    let url = b.url.trim().to_string();
    if url.is_empty() {
        return Err(ApiError::bad(t!("error.url_required")));
    }
    service::validate_url(&url)?;
    if !git::is_available() {
        return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, t!("web.err.no_git")));
    }
    let info = remote::inspect(&url).await;
    let registered = service::list_repos(&st.db).await?.into_iter().find(|r| r.url == url).map(|r| r.name);
    let mut v = serde_json::to_value(&info).unwrap_or_default();
    v["registered_as"] = json!(registered);
    Ok(Json(v))
}

#[derive(Deserialize)]
struct CreateBody {
    url: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    branch: Option<String>,
    /// Pasta-mãe do clone (vazia = pasta dos repositórios).
    #[serde(default)]
    parent_dir: Option<String>,
    #[serde(default)]
    interval_minutes: Option<u64>,
}

fn check_interval(i: Option<u64>) -> Result<(), ApiError> {
    match i {
        Some(n) if n == 0 || n > service::MAX_INTERVAL_MINUTES => Err(ApiError::bad(t!("cli.err.interval_range"))),
        _ => Ok(()),
    }
}

async fn create_repo(State(st): State<St>, _me: Authed, Json(b): Json<CreateBody>) -> ApiResult {
    check_interval(b.interval_minutes)?;
    let input = CreateRepo {
        url: b.url,
        name: b.name,
        description: b.description,
        branch: b.branch,
        path: None,
        parent_dir: b.parent_dir,
        interval_minutes: b.interval_minutes,
    };
    let repo = service::create_repo(&st.db, st.default_repos_dir.clone(), input).await?;
    tokio::spawn(run_sync(st.clone(), repo.id.clone()));
    Ok(Json(repo_json(&repo)))
}

async fn update_repo(State(st): State<St>, _me: Authed, Path(id): Path<String>, Json(b): Json<UpdateRepo>) -> ApiResult {
    check_interval(b.interval_minutes)?;
    let repo = service::update_repo(&st.db, id, b).await.map_err(not_found_or_bad)?;
    Ok(Json(repo_json(&repo)))
}

fn not_found_or_bad(e: String) -> ApiError {
    if e == t!("error.repo_not_found") {
        ApiError::new(StatusCode::NOT_FOUND, e)
    } else {
        ApiError::bad(e)
    }
}

#[derive(Deserialize)]
struct DeleteQuery {
    #[serde(default)]
    delete_files: bool,
}

async fn delete_repo(State(st): State<St>, _me: Authed, Path(id): Path<String>, Query(q): Query<DeleteQuery>) -> ApiResult {
    let (removed, files_deleted) = service::delete_repo(&st.db, id, q.delete_files).await.map_err(not_found_or_bad)?;
    Ok(Json(json!({ "removed": repo_json(&removed), "files_deleted": files_deleted })))
}

async fn sync_repo(State(st): State<St>, _me: Authed, Path(id): Path<String>) -> ApiResult {
    let lookup = id.clone();
    if st.db.call(move |c| db::get_repo(c, &lookup)).await?.is_none() {
        return Err(ApiError::new(StatusCode::NOT_FOUND, t!("error.repo_not_found")));
    }
    if !git::is_available() {
        return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, t!("web.err.no_git")));
    }
    tokio::spawn(run_sync(st.clone(), id));
    Ok(Json(json!({ "ok": true })))
}

async fn sync_all(State(st): State<St>, _me: Authed) -> ApiResult {
    if !git::is_available() {
        return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, t!("web.err.no_git")));
    }
    let ids: Vec<String> = service::list_repos(&st.db).await?.into_iter().filter(|r| !r.paused).map(|r| r.id).collect();
    let n = ids.len();
    for id in ids {
        tokio::spawn(run_sync(st.clone(), id));
    }
    Ok(Json(json!({ "ok": true, "count": n })))
}

#[derive(Deserialize)]
struct SettingsBody {
    repos_dir: Option<String>,
    /// `en`, `ptbr`… ou `auto` (o idioma do sistema).
    language: Option<String>,
}

async fn put_settings(State(st): State<St>, _me: Authed, Json(b): Json<SettingsBody>) -> ApiResult {
    if let Some(dir) = b.repos_dir {
        service::set_repos_dir(&st.db, &dir).await?;
    }
    if let Some(lang) = b.language {
        service::set_language(&st.db, Some(&lang)).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

async fn git_check(State(st): State<St>, _me: Authed) -> ApiResult {
    let v = git::check().await;
    if let Ok(mut g) = st.git_version.write() {
        *g = v.clone();
    }
    Ok(Json(json!({ "git": v })))
}

// ───────────────────────── sincronização ─────────────────────────

async fn run_sync(st: St, id: String) {
    if !git::is_available() {
        return;
    }
    let repo = match service::claim_sync(&st.db, &id, &st.owner).await {
        Ok(Some(r)) => r,
        Ok(None) => return, // outro processo já está sincronizando (ou foi removido)
        Err(e) => {
            eprintln!("[web] {e}");
            return;
        }
    };
    if let Err(e) = service::run_claimed_sync(&st.db, repo, &st.owner).await {
        eprintln!("[web] {e}");
    }
}

/// Mesmo agendador do app desktop: a cada 10 s sincroniza o que venceu o intervalo.
async fn scheduler(st: St) {
    tokio::time::sleep(Duration::from_secs(2)).await;
    let mut last_git_check = std::time::Instant::now();
    loop {
        if !git::is_available() {
            if last_git_check.elapsed() >= Duration::from_secs(60) {
                let v = git::check().await;
                if let Ok(mut g) = st.git_version.write() {
                    *g = v;
                }
                last_git_check = std::time::Instant::now();
            }
            tokio::time::sleep(SCHEDULER_TICK).await;
            continue;
        }
        let now = Utc::now();
        match service::list_repos(&st.db).await {
            Ok(repos) => {
                for r in repos.into_iter().filter(|r| !r.paused && r.status != Status::Syncing).filter(|r| match r.last_attempt {
                    None => true,
                    Some(t) => (now - t).num_seconds() >= (r.interval_minutes as i64) * 60,
                }) {
                    tokio::spawn(run_sync(st.clone(), r.id));
                }
            }
            Err(e) => eprintln!("[web] {e}"),
        }
        tokio::time::sleep(SCHEDULER_TICK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_names() {
        assert_eq!(host_name("exemplo.com:7878"), "exemplo.com");
        assert_eq!(host_name("[::1]:7878"), "::1");
        assert_eq!(host_name("127.0.0.1"), "127.0.0.1");
        assert_eq!(host_name("LocalHost."), "localhost");
        assert_eq!(host_name("::1"), "::1");
    }

    #[test]
    fn cookie_parsing_is_strict() {
        let mut h = HeaderMap::new();
        let tok = "a".repeat(64);
        h.insert(header::COOKIE, HeaderValue::from_str(&format!("x=1; {COOKIE}={tok}")).unwrap());
        assert_eq!(session_token(&h).as_deref(), Some(tok.as_str()));
        h.insert(header::COOKIE, HeaderValue::from_static("sbd_session=../../etc"));
        assert_eq!(session_token(&h), None);
    }
}
