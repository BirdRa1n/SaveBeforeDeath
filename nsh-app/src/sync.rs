//! Estado, agendador e rotina de sincronização — porte de `src-tauri/src/sync.rs`.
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

/// Estado único do processo (o equivalente ao `app.manage(state)` do Tauri).
pub fn shared() -> Shared {
    static STATE: OnceLock<Shared> = OnceLock::new();
    STATE
        .get_or_init(|| {
            let data_dir = env_path("SBD_DATA_DIR").unwrap_or_else(|| {
                // Pasta separada do app Tauri para o piloto não disputar os mesmos JSON.
                env_path("APPDATA").unwrap_or_else(|| PathBuf::from(".")).join("com.savebeforedeath.nsh-pilot")
            });
            let default_repos_dir = env_path("SBD_REPOS_DIR").unwrap_or_else(|| {
                env_path("USERPROFILE")
                    .map(|h| h.join("Documents"))
                    .unwrap_or_else(|| data_dir.clone())
                    .join("SaveBeforeDeath-nsh")
            });
            let _ = std::fs::create_dir_all(&data_dir);
            let _ = std::fs::create_dir_all(&default_repos_dir);
            Arc::new(AppState::new(data_dir, default_repos_dir))
        })
        .clone()
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).map(PathBuf::from)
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
    tokio::time::sleep(Duration::from_secs(2)).await;
    loop {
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
    let ids: Vec<String> = st.store.read().await.repos.iter().filter(|r| !r.paused).map(|r| r.id.clone()).collect();
    for id in ids {
        tokio::spawn(sync_repo(st.clone(), id));
    }
}

pub async fn sync_repo(st: Shared, id: String) {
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

/// Cadastro mínimo (só a URL), com as mesmas validações do `create_repo` do Tauri.
pub async fn add_repo(st: Shared, url: String) -> Result<(), String> {
    let url = url.trim().to_string();
    if url.is_empty() {
        return Err("Informe a URL do repositório".into());
    }
    if url.starts_with('-') || url.contains(char::is_whitespace) || url.contains("::") {
        return Err("URL inválida".into());
    }
    let name = store::name_from_url(&url);
    let repos_dir = st.repos_dir().await;
    let id = {
        let mut store = st.store.write().await;
        if store.repos.iter().any(|r| r.url == url && r.branch.is_none()) {
            return Err("Esse repositório já está cadastrado".into());
        }
        let path = unique_dir(&repos_dir, &store::slug(&name), &store.repos);
        let repo = Repo::new(name, url, None, path.display().to_string(), 15);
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
