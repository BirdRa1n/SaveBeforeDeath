//! Autenticação do painel web: credenciais em arquivo, sessões, código de
//! configuração do primeiro acesso e limite de tentativas.
//!
//! - As credenciais ficam em `web-auth.json` na pasta de dados (permissão 0600
//!   no Linux), com a senha em Argon2id. Nada disso vai para o banco do app.
//! - Até o primeiro acesso ser configurado, só quem tem o código de
//!   configuração (mostrado no terminal e gravado em `web-setup-code`, também
//!   0600) consegue definir as credenciais. Assim ninguém na rede "toma" o
//!   painel antes do dono.
//! - Cada arquivo de credenciais tem uma `generation`: trocar a senha ou o modo
//!   gera outra, o que derruba todas as sessões abertas.

use std::{
    collections::HashMap,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use serde::{Deserialize, Serialize};

pub const AUTH_FILE: &str = "web-auth.json";
pub const CODE_FILE: &str = "web-setup-code";

pub const MIN_PASSWORD: usize = 8;
pub const MAX_PASSWORD: usize = 256;
pub const MAX_USERNAME: usize = 64;

/// Sessão expira depois de 12 h sem uso.
pub const SESSION_IDLE: Duration = Duration::from_secs(12 * 60 * 60);
const MAX_SESSIONS: usize = 200;

/// A partir da 5ª falha seguida, o IP espera; cada nova falha dobra a espera (até 1 h).
const FREE_ATTEMPTS: u32 = 5;
const BASE_LOCK: Duration = Duration::from_secs(60);
const MAX_LOCK: Duration = Duration::from_secs(60 * 60);
/// Falhas mais antigas que isso são esquecidas.
const FAIL_WINDOW: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Usuário e senha.
    Password,
    /// Sem senha: qualquer um que alcance a porta controla o painel.
    Open,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuthConfig {
    pub mode: Mode,
    #[serde(default)]
    pub username: Option<String>,
    /// Hash PHC (Argon2id).
    #[serde(default)]
    pub password_hash: Option<String>,
    /// Muda a cada alteração: sessões de uma geração antiga deixam de valer.
    pub generation: String,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

// ───────────────────────── aleatoriedade ─────────────────────────

pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::getrandom(&mut buf).expect("gerador aleatório do sistema indisponível");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// Código legível, sem caracteres ambíguos (0/O, 1/I/L): `K7QX-M2PD`.
pub fn new_setup_code() -> String {
    const ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
    let mut buf = [0u8; 8];
    getrandom::getrandom(&mut buf).expect("gerador aleatório do sistema indisponível");
    // 256 % 31 != 0: rejeita os bytes do fim para não enviesar.
    let mut out = String::new();
    let mut extra = [0u8; 1];
    for mut b in buf {
        while b as usize >= 256 - (256 % ALPHABET.len()) {
            getrandom::getrandom(&mut extra).expect("gerador aleatório do sistema indisponível");
            b = extra[0];
        }
        if out.len() == 4 {
            out.push('-');
        }
        out.push(ALPHABET[b as usize % ALPHABET.len()] as char);
    }
    out
}

/// Normaliza o que o usuário digitou: maiúsculas, sem espaços nem hífens.
pub fn normalize_code(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
}

/// Comparação em tempo constante (para o tamanho dado).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// ───────────────────────── senha ─────────────────────────

pub fn hash_password(password: &str) -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|e| sbd_core::t!("web.err.random", error = e))?;
    let salt = SaltString::encode_b64(&bytes).map_err(|e| e.to_string())?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| sbd_core::t!("web.err.hash", error = e))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

pub fn validate_username(u: &str) -> Result<String, String> {
    let u = u.trim();
    if u.is_empty() {
        return Err(sbd_core::t!("web.form.err_user"));
    }
    if u.chars().count() > MAX_USERNAME {
        return Err(sbd_core::t!("web.err.user_too_long", max = MAX_USERNAME));
    }
    if u.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(sbd_core::t!("web.form.err_user_spaces"));
    }
    Ok(u.to_string())
}

pub fn validate_password(p: &str) -> Result<(), String> {
    let n = p.chars().count();
    if n < MIN_PASSWORD {
        return Err(sbd_core::t!("web.form.err_password_short", min = MIN_PASSWORD));
    }
    if p.len() > MAX_PASSWORD {
        return Err(sbd_core::t!("web.err.password_too_long", max = MAX_PASSWORD));
    }
    Ok(())
}

// ───────────────────────── arquivos ─────────────────────────

pub fn auth_path(data_dir: &Path) -> PathBuf {
    data_dir.join(AUTH_FILE)
}

pub fn code_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CODE_FILE)
}

/// `Ok(None)`: ainda não configurado. Um arquivo corrompido é erro (não vira "sem senha").
pub fn load(data_dir: &Path) -> Result<Option<AuthConfig>, String> {
    let path = auth_path(data_dir);
    match std::fs::read_to_string(&path) {
        Ok(s) => {
            let cfg: AuthConfig =
                serde_json::from_str(&s).map_err(|e| sbd_core::t!("web.err.auth_corrupt", path = path.display(), error = e))?;
            if cfg.mode == Mode::Password && (cfg.username.is_none() || cfg.password_hash.is_none()) {
                return Err(sbd_core::t!("web.err.auth_incomplete", path = path.display()));
            }
            Ok(Some(cfg))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(sbd_core::t!("web.err.read", path = path.display(), error = e)),
    }
}

/// Grava só para o dono (0600) e de forma atômica (arquivo temporário + rename).
pub fn write_private(path: &Path, contents: &str) -> Result<(), String> {
    let dir = path.parent().ok_or_else(|| sbd_core::t!("web.err.bad_folder"))?;
    std::fs::create_dir_all(dir).map_err(|e| sbd_core::t!("db.create_dir", path = dir.display(), error = e))?;
    let tmp = dir.join(format!(".{}.{}.tmp", path.file_name().and_then(|f| f.to_str()).unwrap_or("arquivo"), random_hex(6)));
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(contents.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        sbd_core::t!("web.err.write", path = path.display(), error = e)
    })
}

pub fn save(data_dir: &Path, cfg: &AuthConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    write_private(&auth_path(data_dir), &json)
}

pub fn new_config(mode: Mode, username: Option<String>, password: Option<&str>) -> Result<AuthConfig, String> {
    let password_hash = match (mode, password) {
        (Mode::Password, Some(p)) => Some(hash_password(p)?),
        (Mode::Password, None) => return Err("Informe a senha".into()),
        (Mode::Open, _) => None,
    };
    Ok(AuthConfig {
        mode,
        username: if mode == Mode::Password { username } else { None },
        password_hash,
        generation: random_hex(16),
        updated_at: chrono::Utc::now(),
    })
}

/// Código de configuração atual (gera e grava um novo se não houver).
pub fn ensure_setup_code(data_dir: &Path) -> Result<String, String> {
    if let Some(code) = read_setup_code(data_dir) {
        return Ok(code);
    }
    let code = new_setup_code();
    write_private(&code_path(data_dir), &format!("{code}\n"))?;
    Ok(code)
}

pub fn read_setup_code(data_dir: &Path) -> Option<String> {
    let s = std::fs::read_to_string(code_path(data_dir)).ok()?;
    let s = s.trim().to_string();
    (normalize_code(&s).len() == 8).then_some(s)
}

/// Apaga credenciais e código; o próximo acesso pede para configurar de novo.
pub fn reset(data_dir: &Path) -> Result<String, String> {
    for p in [auth_path(data_dir), code_path(data_dir)] {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(sbd_core::t!("web.err.delete", path = p.display(), error = e)),
        }
    }
    ensure_setup_code(data_dir)
}

// ───────────────────────── sessões ─────────────────────────

struct Session {
    generation: String,
    username: Option<String>,
    last_seen: Instant,
    created: Instant,
}

#[derive(Default)]
pub struct Sessions {
    map: Mutex<HashMap<String, Session>>,
}

impl Sessions {
    pub fn create(&self, generation: &str, username: Option<String>) -> String {
        let token = random_hex(32);
        let mut map = self.map.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        map.retain(|_, s| now.duration_since(s.last_seen) < SESSION_IDLE);
        if map.len() >= MAX_SESSIONS {
            if let Some(oldest) = map.iter().min_by_key(|(_, s)| s.created).map(|(k, _)| k.clone()) {
                map.remove(&oldest);
            }
        }
        map.insert(token.clone(), Session { generation: generation.to_string(), username, last_seen: now, created: now });
        token
    }

    /// Sessão válida para a geração atual? Renova o prazo.
    pub fn check(&self, token: &str, generation: &str) -> Option<Option<String>> {
        let mut map = self.map.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        let valid = match map.get_mut(token) {
            Some(s) if s.generation == generation && now.duration_since(s.last_seen) < SESSION_IDLE => {
                s.last_seen = now;
                return Some(s.username.clone());
            }
            Some(_) => false,
            None => return None,
        };
        if !valid {
            map.remove(token);
        }
        None
    }

    pub fn remove(&self, token: &str) {
        self.map.lock().unwrap_or_else(|p| p.into_inner()).remove(token);
    }

    pub fn clear(&self) {
        self.map.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }
}

// ───────────────────────── limite de tentativas ─────────────────────────

struct Attempts {
    fails: u32,
    last_fail: Instant,
    locked_until: Option<Instant>,
}

#[derive(Default)]
pub struct Limiter {
    map: Mutex<HashMap<IpAddr, Attempts>>,
}

impl Limiter {
    /// `Err(segundos)` se o IP está bloqueado.
    pub fn check(&self, ip: IpAddr) -> Result<(), u64> {
        let map = self.map.lock().unwrap_or_else(|p| p.into_inner());
        match map.get(&ip).and_then(|a| a.locked_until) {
            Some(until) if until > Instant::now() => Err((until - Instant::now()).as_secs().max(1)),
            _ => Ok(()),
        }
    }

    pub fn fail(&self, ip: IpAddr) {
        let mut map = self.map.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        // Não deixa o mapa crescer sem limite com IPs variados.
        if map.len() > 10_000 {
            map.retain(|_, a| now.duration_since(a.last_fail) < FAIL_WINDOW);
        }
        let a = map.entry(ip).or_insert(Attempts { fails: 0, last_fail: now, locked_until: None });
        if now.duration_since(a.last_fail) > FAIL_WINDOW {
            a.fails = 0;
        }
        a.fails += 1;
        a.last_fail = now;
        if a.fails >= FREE_ATTEMPTS {
            let exp = (a.fails - FREE_ATTEMPTS).min(10);
            let lock = BASE_LOCK.saturating_mul(1 << exp).min(MAX_LOCK);
            a.locked_until = Some(now + lock);
        }
    }

    pub fn success(&self, ip: IpAddr) {
        self.map.lock().unwrap_or_else(|p| p.into_inner()).remove(&ip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_code_format() {
        for _ in 0..200 {
            let c = new_setup_code();
            assert_eq!(c.len(), 9);
            assert_eq!(&c[4..5], "-");
            assert!(c.chars().all(|ch| ch == '-' || "23456789ABCDEFGHJKMNPQRSTUVWXYZ".contains(ch)));
        }
        assert_eq!(normalize_code(" k7qx-m2pd "), "K7QXM2PD");
    }

    #[test]
    fn password_roundtrip() {
        let h = hash_password("correta-123").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("correta-123", &h));
        assert!(!verify_password("errada-123", &h));
        assert!(!verify_password("x", "lixo"));
    }

    #[test]
    fn validation() {
        assert!(validate_password("1234567").is_err());
        assert!(validate_password("12345678").is_ok());
        assert!(validate_username("  ").is_err());
        assert!(validate_username("a b").is_err());
        assert_eq!(validate_username(" admin ").unwrap(), "admin");
    }

    #[test]
    fn limiter_locks_after_failures() {
        let l = Limiter::default();
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        for _ in 0..FREE_ATTEMPTS - 1 {
            l.fail(ip);
            assert!(l.check(ip).is_ok());
        }
        l.fail(ip);
        assert!(l.check(ip).is_err());
        let other: IpAddr = "10.0.0.2".parse().unwrap();
        assert!(l.check(other).is_ok());
        l.success(ip);
        assert!(l.check(ip).is_ok());
    }

    #[test]
    fn sessions_follow_generation() {
        let s = Sessions::default();
        let t = s.create("g1", Some("admin".into()));
        assert_eq!(s.check(&t, "g1"), Some(Some("admin".into())));
        assert_eq!(s.check(&t, "g2"), None, "geração nova derruba a sessão");
        assert_eq!(s.check(&t, "g1"), None, "e ela não volta");
        assert_eq!(s.check("inexistente", "g1"), None);
    }

    #[test]
    fn files_are_private_and_reset_works() {
        let dir = std::env::temp_dir().join(format!("sbd-auth-test-{}", random_hex(4)));
        let code = ensure_setup_code(&dir).unwrap();
        assert_eq!(read_setup_code(&dir).as_deref(), Some(code.as_str()));
        let cfg = new_config(Mode::Password, Some("admin".into()), Some("segredo-123")).unwrap();
        save(&dir, &cfg).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(auth_path(&dir)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
            let mode = std::fs::metadata(code_path(&dir)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let loaded = load(&dir).unwrap().unwrap();
        assert_eq!(loaded.username.as_deref(), Some("admin"));
        let new_code = reset(&dir).unwrap();
        assert!(load(&dir).unwrap().is_none());
        assert_ne!(normalize_code(&new_code).len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
