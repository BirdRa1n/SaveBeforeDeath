//! Estado, agendador, rotina de sincronização e os comandos da interface.
//!
//! A lógica é a mesma; muda só o "fio" com a interface: em vez de
//! `AppHandle::emit("state-changed")`, um `tokio::sync::watch` que a UI escuta.
//! Tudo aqui roda nas threads do tokio (`nsh_core::prelude::background`).

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};

use chrono::Utc;
use tokio::sync::{Mutex, RwLock, watch};

use crate::{
    git,
    remote::RemoteInfo,
    store::{self, Event, EventKind, Repo, Status, Store},
};

const SCHEDULER_TICK: Duration = Duration::from_secs(10);

pub struct AppState {
    pub store: RwLock<Store>,
    syncing: Mutex<HashSet<String>>,
    pub data_dir: PathBuf,
    pub default_repos_dir: PathBuf,
    /// Incrementado a cada mudança; a UI relê o store quando ele muda.
    changed: watch::Sender<u64>,
}

pub type Shared = Arc<AppState>;

/// Estado único do processo.
pub fn shared() -> Shared {
    static STATE: OnceLock<Shared> = OnceLock::new();
    STATE
        .get_or_init(|| {
            // As mesmas pastas da versão Tauri (0.x): quem atualiza mantém os repositórios.
            let data_dir = env_path("SBD_DATA_DIR").unwrap_or_else(|| app_data_base().join("com.savebeforedeath.desktop"));
            let default_repos_dir = env_path("SBD_REPOS_DIR")
                .unwrap_or_else(|| documents_dir().unwrap_or_else(|| data_dir.clone()).join("SaveBeforeDeath"));
            let _ = std::fs::create_dir_all(&data_dir);
            let _ = std::fs::create_dir_all(&default_repos_dir);
            Arc::new(AppState::new(data_dir, default_repos_dir))
        })
        .clone()
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).map(PathBuf::from)
}

/// Pasta dos dados do app: `%APPDATA%` no Windows, `$XDG_DATA_HOME` (`~/.local/share`) no Linux.
fn app_data_base() -> PathBuf {
    #[cfg(windows)]
    let base = env_path("APPDATA");
    #[cfg(not(windows))]
    let base = env_path("XDG_DATA_HOME").or_else(|| env_path("HOME").map(|h| h.join(".local/share")));
    base.unwrap_or_else(|| PathBuf::from("."))
}

/// Pasta Documentos do usuário. No Linux vem de `~/.config/user-dirs.dirs` (pode estar
/// traduzida, ex.: `~/Documentos`); sem ela, usa a pasta pessoal em vez da pasta de dados (oculta).
fn documents_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return env_path("USERPROFILE").map(|h| h.join("Documents"));
    #[cfg(not(windows))]
    {
        let home = env_path("HOME")?;
        let config = env_path("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let xdg = std::fs::read_to_string(config.join("user-dirs.dirs")).ok().and_then(|s| {
            s.lines().find_map(|l| {
                let v = l.trim().strip_prefix("XDG_DOCUMENTS_DIR=")?.trim_matches('"');
                let p = match v.strip_prefix("$HOME") {
                    Some(rest) => home.join(rest.trim_start_matches('/')),
                    None => PathBuf::from(v),
                };
                // "$HOME/" sozinho é como o xdg-user-dirs marca "desativada".
                (p != home && p.is_absolute()).then_some(p)
            })
        });
        Some(xdg.filter(|p| p.is_dir()).or_else(|| Some(home.join("Documents")).filter(|p| p.is_dir())).unwrap_or(home))
    }
}

impl AppState {
    fn new(data_dir: PathBuf, default_repos_dir: PathBuf) -> Self {
        let mut store = Store::load(&data_dir);
        for r in store.repos.iter_mut() {
            if r.status == Status::Syncing {
                r.status = Status::Idle;
            }
        }
        store.save(&data_dir);
        Self {
            store: RwLock::new(store),
            syncing: Mutex::new(HashSet::new()),
            data_dir,
            default_repos_dir,
            changed: watch::channel(0).0,
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    fn notify(&self) {
        self.changed.send_modify(|v| *v += 1);
    }

    pub async fn repos_dir(&self) -> PathBuf {
        self.store
            .read()
            .await
            .settings
            .repos_dir
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_repos_dir.clone())
    }
}

pub async fn scheduler(st: Shared) {
    git::check().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    loop {
        // Sem git o app fica bloqueado; a interface refaz a verificação.
        if !git::is_available() {
            tokio::time::sleep(SCHEDULER_TICK).await;
            continue;
        }
        let due: Vec<String> = {
            let store = st.store.read().await;
            let now = Utc::now();
            store
                .repos
                .iter()
                .filter(|r| !r.paused)
                .filter(|r| match r.last_attempt {
                    None => true,
                    Some(t) => (now - t).num_seconds() >= (r.interval_minutes as i64) * 60,
                })
                .map(|r| r.id.clone())
                .collect()
        };
        for id in due {
            tokio::spawn(sync_repo(st.clone(), id));
        }
        tokio::time::sleep(SCHEDULER_TICK).await;
    }
}

pub async fn sync_all(st: Shared) {
    if !git::is_available() {
        return;
    }
    let ids: Vec<String> = st.store.read().await.repos.iter().filter(|r| !r.paused).map(|r| r.id.clone()).collect();
    for id in ids {
        tokio::spawn(sync_repo(st.clone(), id));
    }
}

pub async fn sync_repo(st: Shared, id: String) {
    if !git::is_available() {
        return;
    }
    if !st.syncing.lock().await.insert(id.clone()) {
        return;
    }
    let repo = {
        let mut store = st.store.write().await;
        let repo = store.repos.iter_mut().find(|r| r.id == id).map(|r| {
            r.status = Status::Syncing;
            r.last_attempt = Some(Utc::now());
            r.clone()
        });
        store.save(&st.data_dir);
        repo
    };
    let Some(repo) = repo else {
        st.syncing.lock().await.remove(&id);
        return;
    };
    st.notify();

    let result = git::sync(&repo).await;
    let now = Utc::now();
    {
        let mut store = st.store.write().await;
        let mut event = None;
        if let Some(r) = store.repos.iter_mut().find(|r| r.id == id) {
            match result {
                Ok(out) => {
                    r.status = Status::Ok;
                    r.last_sync = Some(now);
                    r.last_error = None;
                    r.mark_online(now);
                    r.last_pulled = out.pulled;
                    r.total_pulled += out.pulled as u64;
                    if out.commit.is_some() {
                        r.last_commit = out.commit;
                    }
                    r.current_branch = out.branch.or(r.current_branch.take());
                    if out.cloned {
                        event = Some((EventKind::Clone, format!("Clonado ({} commits)", out.pulled), out.pulled));
                    } else if out.pulled > 0 {
                        let s = if out.pulled == 1 { "novo commit" } else { "novos commits" };
                        event = Some((EventKind::Pull, format!("{} {s}", out.pulled), out.pulled));
                    }
                }
                Err(git::SyncError::Offline(msg)) => {
                    let was_offline = r.remote_online == Some(false);
                    r.status = Status::Offline;
                    r.last_error = Some(msg.clone());
                    r.mark_offline(now);
                    if !was_offline {
                        event = Some((EventKind::Offline, format!("Remoto indisponível — {}", first_line(&msg)), 0));
                    }
                }
                Err(git::SyncError::Failed(msg)) => {
                    r.status = Status::Error;
                    r.last_error = Some(msg.clone());
                    r.mark_online(now);
                    event = Some((EventKind::Error, first_line(&msg), 0));
                }
            }
            let (rid, rname) = (r.id.clone(), r.name.clone());
            if let Some((kind, message, commits)) = event {
                store.push_event(Event::new(&rid, &rname, kind, message, commits));
            }
        }
        store.save(&st.data_dir);
    }
    st.syncing.lock().await.remove(&id);
    st.notify();
}

// ───────────── Comandos da interface ─────────────

/// Dados do formulário de cadastro/edição.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RepoInput {
    pub url: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub branch: Option<String>,
    pub path: Option<String>,
    pub interval_minutes: u64,
}

/// Consulta a origin antes do cadastro (plataforma, branches, descrição…).
pub async fn inspect_remote(st: Shared, url: String) -> Result<(RemoteInfo, Option<String>), String> {
    let url = url.trim().to_string();
    validate_url(&url)?;
    let info = crate::remote::inspect(&url).await;
    let registered = st.store.read().await.repos.iter().find(|r| r.url == url).map(|r| r.name.clone());
    Ok((info, registered))
}

pub async fn create_repo(st: Shared, input: RepoInput) -> Result<(), String> {
    require_git()?;
    let url = input.url.trim().to_string();
    if url.is_empty() {
        return Err("Informe a URL do repositório".into());
    }
    validate_url(&url)?;
    let name = clean(input.name).unwrap_or_else(|| store::name_from_url(&url));
    let branch = clean(input.branch);
    validate_branch(branch.as_deref())?;
    let interval = input.interval_minutes.clamp(1, 7 * 24 * 60);
    let repos_dir = st.repos_dir().await;
    let id = {
        let mut store = st.store.write().await;
        if store.repos.iter().any(|r| r.url == url && r.branch == branch) {
            return Err("Esse repositório já está cadastrado".into());
        }
        let path = match clean(input.path) {
            Some(p) => {
                let p = PathBuf::from(p);
                if p.is_absolute() { p } else { repos_dir.join(p) }
            }
            None => unique_dir(&repos_dir, &store::slug(&name), &store.repos),
        };
        if store.repos.iter().any(|r| Path::new(&r.path) == path) {
            return Err("Já existe um repositório usando essa pasta".into());
        }
        let mut repo = Repo::new(name, url, branch, path.display().to_string(), interval);
        repo.description = clean(input.description);
        store.push_event(Event::new(&repo.id, &repo.name, EventKind::Added, "Repositório adicionado".into(), 0));
        let id = repo.id.clone();
        store.repos.push(repo);
        store.save(&st.data_dir);
        id
    };
    st.notify();
    tokio::spawn(sync_repo(st, id));
    Ok(())
}

pub async fn update_repo(st: Shared, id: String, input: RepoInput) -> Result<(), String> {
    {
        let mut store = st.store.write().await;
        let repo = store.repos.iter_mut().find(|r| r.id == id).ok_or("Repositório não encontrado")?;
        if let Some(name) = clean(input.name) {
            repo.name = name;
        }
        repo.description = clean(input.description);
        if let Some(url) = clean(Some(input.url)) {
            validate_url(&url)?;
            repo.url = url;
        }
        let b = clean(input.branch);
        validate_branch(b.as_deref())?;
        repo.branch = b;
        repo.interval_minutes = input.interval_minutes.clamp(1, 7 * 24 * 60);
        store.save(&st.data_dir);
    }
    st.notify();
    Ok(())
}

pub async fn set_paused(st: Shared, id: String, paused: bool) -> Result<(), String> {
    {
        let mut store = st.store.write().await;
        let repo = store.repos.iter_mut().find(|r| r.id == id).ok_or("Repositório não encontrado")?;
        repo.paused = paused;
        store.save(&st.data_dir);
    }
    st.notify();
    Ok(())
}

/// Remove do cadastro; com `delete_files`, apaga a cópia local (só se for um repositório git).
pub async fn delete_repo(st: Shared, id: String, delete_files: bool) -> Result<bool, String> {
    let removed = {
        let mut store = st.store.write().await;
        let idx = store.repos.iter().position(|r| r.id == id).ok_or("Repositório não encontrado")?;
        let removed = store.repos.remove(idx);
        store.push_event(Event::new(&removed.id, &removed.name, EventKind::Removed, "Repositório removido".into(), 0));
        store.save(&st.data_dir);
        removed
    };
    let mut files_deleted = false;
    if delete_files {
        let path = PathBuf::from(&removed.path);
        if path.join(".git").exists() {
            files_deleted = git::force_remove(&path).await;
        }
    }
    st.notify();
    Ok(files_deleted)
}

/// `None` mantém; `Some("")` volta para a pasta padrão.
pub async fn set_repos_dir(st: Shared, dir: String) -> Result<(), String> {
    {
        let mut store = st.store.write().await;
        let dir = dir.trim().to_string();
        if dir.is_empty() {
            store.settings.repos_dir = None;
        } else {
            let p = PathBuf::from(&dir);
            if !p.is_absolute() {
                return Err("Use um caminho absoluto".into());
            }
            std::fs::create_dir_all(&p).map_err(|e| format!("Não foi possível criar a pasta: {e}"))?;
            store.settings.repos_dir = Some(dir);
        }
        store.save(&st.data_dir);
    }
    st.notify();
    Ok(())
}

pub async fn set_close_to_tray(st: Shared, on: bool) {
    {
        let mut store = st.store.write().await;
        store.settings.close_to_tray = on;
        store.save(&st.data_dir);
    }
    st.notify();
}

pub async fn set_auto_update(st: Shared, on: bool) {
    {
        let mut store = st.store.write().await;
        store.settings.auto_update = on;
        store.save(&st.data_dir);
    }
    st.notify();
}

/// Pastas que "Abrir pasta" aceita: só as que o app conhece.
pub async fn known_folder(st: &Shared, path: &str) -> Result<(), String> {
    let known = st.store.read().await.repos.iter().any(|r| r.path == path)
        || Path::new(path) == st.data_dir
        || Path::new(path) == st.repos_dir().await;
    if !known {
        return Err("Pasta desconhecida".into());
    }
    if !Path::new(path).exists() {
        return Err("A pasta ainda não existe".into());
    }
    Ok(())
}

/// Procura o git (inclusive nas pastas padrão de instalação). `None` = não instalado.
pub async fn check_git() -> Option<String> {
    git::check().await
}

pub const GIT_DOWNLOAD_URL: &str = git::DOWNLOAD_URL;

fn require_git() -> Result<(), String> {
    if git::is_available() {
        Ok(())
    } else {
        Err("Git não encontrado. Instale o Git para usar o SaveBeforeDeath.".into())
    }
}

// ───────────── Iniciar com o sistema ─────────────
//
// O `set_launch_at_login` do nsh grava só o caminho do executável, sem
// argumentos — não dá para iniciar com `--minimized`. Então gravamos a
// entrada nós mesmos, como o tauri-plugin-autostart faz: no Windows o valor
// em `Run` do registro, no Linux um `.desktop` em `~/.config/autostart`.

pub const MINIMIZED_ARG: &str = "--minimized";

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
/// O mesmo nome que o tauri-plugin-autostart usava: atualizar substitui a entrada antiga.
#[cfg(windows)]
const RUN_VALUE: &str = "SaveBeforeDeath";

#[cfg(windows)]
fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut cmd = std::process::Command::new("reg");
    cmd.args(args).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.output()
}

#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    reg(&["query", RUN_KEY, "/v", RUN_VALUE])
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains(&*exe.to_string_lossy()))
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn set_autostart(on: bool) -> Result<(), String> {
    let out = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let command = format!("\"{}\" {MINIMIZED_ARG}", exe.display());
        reg(&["add", RUN_KEY, "/v", RUN_VALUE, "/t", "REG_SZ", "/d", &command, "/f"])
    } else {
        reg(&["delete", RUN_KEY, "/v", RUN_VALUE, "/f"])
    }
    .map_err(|e| e.to_string())?;
    if out.status.success() || !on {
        Ok(())
    } else {
        Err(format!(
            "Não foi possível alterar a inicialização automática: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// `~/.config/autostart/SaveBeforeDeath.desktop` (XDG Autostart).
#[cfg(not(windows))]
fn autostart_file() -> Option<PathBuf> {
    let config = env_path("XDG_CONFIG_HOME").or_else(|| env_path("HOME").map(|h| h.join(".config")))?;
    Some(config.join("autostart").join("SaveBeforeDeath.desktop"))
}

/// O executável a iniciar: num AppImage, o próprio `.AppImage` (o `current_exe` fica
/// numa montagem temporária que some quando o app fecha).
#[cfg(not(windows))]
fn autostart_exe() -> Result<PathBuf, String> {
    env_path("APPIMAGE").map(Ok).unwrap_or_else(|| std::env::current_exe().map_err(|e| e.to_string()))
}

/// `Exec` da entrada: caminho entre aspas, com `\`, `"`, `` ` `` e `$` escapados (Desktop Entry Spec).
#[cfg(not(windows))]
fn autostart_exec(exe: &Path) -> String {
    let mut quoted = String::from('"');
    for c in exe.to_string_lossy().chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    // O próprio arquivo é lido com escapes de string: cada `\` vira `\\`.
    format!("{} {MINIMIZED_ARG}", quoted.replace('\\', "\\\\"))
}

#[cfg(not(windows))]
pub fn autostart_enabled() -> bool {
    let (Some(file), Ok(exe)) = (autostart_file(), autostart_exe()) else { return false };
    std::fs::read_to_string(file)
        .map(|s| s.lines().any(|l| l.strip_prefix("Exec=") == Some(autostart_exec(&exe).as_str())))
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn set_autostart(on: bool) -> Result<(), String> {
    let file = autostart_file().ok_or("Pasta pessoal ($HOME) não encontrada")?;
    let fail = |e: std::io::Error| format!("Não foi possível alterar a inicialização automática: {e}");
    if !on {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(fail(e)),
            _ => Ok(()),
        };
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=SaveBeforeDeath\nComment=Sincronização automática de repositórios Git\n\
         Exec={}\nIcon=com.savebeforedeath.desktop\nTerminal=false\nStartupNotify=false\nX-GNOME-Autostart-enabled=true\n",
        autostart_exec(&autostart_exe()?)
    );
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    std::fs::write(&file, entry).map_err(fail)
}

fn clean(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn validate_url(url: &str) -> Result<(), String> {
    if url.starts_with('-') || url.contains(char::is_whitespace) || url.contains("::") {
        return Err("URL inválida".into());
    }
    Ok(())
}

fn validate_branch(b: Option<&str>) -> Result<(), String> {
    match b {
        Some(b) if b.starts_with('-') || b.contains(char::is_whitespace) || b.contains("..") => {
            Err("Branch inválida".into())
        }
        _ => Ok(()),
    }
}

fn unique_dir(root: &Path, base: &str, repos: &[Repo]) -> PathBuf {
    let taken = |p: &Path| p.exists() || repos.iter().any(|r| Path::new(&r.path) == p);
    let mut candidate = root.join(base);
    let mut n = 2;
    while taken(&candidate) {
        candidate = root.join(format!("{base}-{n}"));
        n += 1;
    }
    candidate
}

/// Linha mais útil da saída do git (usada também por `git.rs`).
pub fn first_line(s: &str) -> String {
    let lines: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines
        .iter()
        .find(|l| l.starts_with("fatal:") || l.starts_with("error:"))
        .or_else(|| lines.iter().find(|l| !l.starts_with("Cloning into")))
        .or(lines.first())
        .copied()
        .unwrap_or("erro desconhecido")
        .chars()
        .take(200)
        .collect()
}
