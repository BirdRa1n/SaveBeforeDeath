//! Estado da aplicação, agendador e rotina de sincronização.
//!
//! Cada repositório é sincronizado periodicamente:
//!   1. `git fetch origin`    → define se o remoto está ONLINE ou OFFLINE
//!   2. `git merge --ff-only` → aplica os novos commits na cópia local
//! Se o remoto deixar de existir (fetch falha), a cópia local é mantida intacta
//! e o repositório passa a ser exibido como "offline".

use std::{collections::HashSet, path::PathBuf, sync::Arc, time::Duration};

use chrono::Utc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{Mutex, RwLock};

use crate::{
    git,
    store::{Event, EventKind, Status, Store},
};

/// Intervalo em que o agendador verifica quais repositórios estão "vencidos".
const SCHEDULER_TICK: Duration = Duration::from_secs(10);

pub struct AppState {
    pub store: RwLock<Store>,
    pub syncing: Mutex<HashSet<String>>,
    pub data_dir: PathBuf,
    pub default_repos_dir: PathBuf,
}

pub type Shared = Arc<AppState>;

impl AppState {
    pub fn new(data_dir: PathBuf, default_repos_dir: PathBuf) -> Self {
        let mut store = Store::load(&data_dir);
        // Um processo anterior pode ter morrido no meio de uma sincronização.
        for r in store.repos.iter_mut() {
            if r.status == Status::Syncing {
                r.status = Status::Idle;
            }
        }
        store.save(&data_dir);
        Self { store: RwLock::new(store), syncing: Mutex::new(HashSet::new()), data_dir, default_repos_dir }
    }

    /// Pasta onde novos repositórios são clonados.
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

fn state(app: &AppHandle) -> Shared {
    app.state::<Shared>().inner().clone()
}

/// Avisa a interface e atualiza a dica da bandeja.
pub async fn notify(app: &AppHandle) {
    let _ = app.emit("state-changed", ());
    let st = state(app);
    let store = st.store.read().await;
    let total = store.repos.len();
    let offline = store.repos.iter().filter(|r| r.remote_online == Some(false)).count();
    let errors = store.repos.iter().filter(|r| r.status == Status::Error).count();
    let syncing = store.repos.iter().filter(|r| r.status == Status::Syncing).count();
    let mut tip = format!("SaveBeforeDeath — {total} repositório(s)");
    if syncing > 0 {
        tip.push_str(&format!("\nSincronizando {syncing}…"));
    }
    if offline > 0 {
        tip.push_str(&format!("\n{offline} offline"));
    }
    if errors > 0 {
        tip.push_str(&format!("\n{errors} com erro"));
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(tip));
    }
}

pub async fn scheduler(app: AppHandle) {
    git::check().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    loop {
        // Sem git o app fica bloqueado; a interface refaz a verificação.
        if !git::is_available() {
            tokio::time::sleep(SCHEDULER_TICK).await;
            continue;
        }
        let due: Vec<String> = {
            let st = state(&app);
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
            tauri::async_runtime::spawn(sync_repo(app.clone(), id));
        }
        tokio::time::sleep(SCHEDULER_TICK).await;
    }
}

pub async fn sync_repo(app: AppHandle, id: String) {
    if !git::is_available() {
        return;
    }
    let st = state(&app);
    if !st.syncing.lock().await.insert(id.clone()) {
        return; // já está sincronizando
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
    notify(&app).await;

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
                    // O remoto respondeu (fetch ok), mas aplicar os commits falhou.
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
    notify(&app).await;
}

pub async fn sync_all(app: &AppHandle) -> usize {
    if !git::is_available() {
        return 0;
    }
    let ids: Vec<String> =
        state(app).store.read().await.repos.iter().filter(|r| !r.paused).map(|r| r.id.clone()).collect();
    let n = ids.len();
    for id in ids {
        tauri::async_runtime::spawn(sync_repo(app.clone(), id));
    }
    n
}

/// Linha mais útil da saída do git: prefere `fatal:`/`error:` à primeira linha.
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
