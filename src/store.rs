//! Modelo de dados e persistência em JSON (`data/repos.json` e `data/activity.json`).

use std::{collections::VecDeque, path::Path};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

const MAX_EVENTS: usize = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Ainda não sincronizado.
    #[default]
    Idle,
    Syncing,
    /// Última sincronização deu certo.
    Ok,
    /// O remoto respondeu, mas aplicar as mudanças falhou (conflito, pasta suja…).
    Error,
    /// O `fetch` falhou: remoto removido, sem acesso ou sem rede.
    Offline,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommitInfo {
    pub hash: String,
    pub short_hash: String,
    pub message: String,
    pub author: String,
    pub date: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Repo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub url: String,
    pub branch: Option<String>,
    pub path: String,
    pub interval_minutes: u64,
    #[serde(default)]
    pub paused: bool,
    pub created_at: DateTime<Utc>,

    #[serde(default)]
    pub status: Status,
    /// `Some(true)` = último fetch funcionou; `Some(false)` = remoto inacessível.
    #[serde(default)]
    pub remote_online: Option<bool>,
    /// Última vez em que o remoto respondeu.
    #[serde(default)]
    pub last_seen_online: Option<DateTime<Utc>>,
    /// Desde quando o remoto está offline (limpo quando volta).
    #[serde(default)]
    pub offline_since: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_sync: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_attempt: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub last_commit: Option<CommitInfo>,
    #[serde(default)]
    pub current_branch: Option<String>,
    #[serde(default)]
    pub last_pulled: u32,
    #[serde(default)]
    pub total_pulled: u64,
}

impl Repo {
    pub fn new(name: String, url: String, branch: Option<String>, path: String, interval_minutes: u64) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            description: None,
            url,
            branch,
            path,
            interval_minutes,
            paused: false,
            created_at: Utc::now(),
            status: Status::Idle,
            remote_online: None,
            last_seen_online: None,
            offline_since: None,
            last_sync: None,
            last_attempt: None,
            last_error: None,
            last_commit: None,
            current_branch: None,
            last_pulled: 0,
            total_pulled: 0,
        }
    }

    pub fn mark_online(&mut self, now: DateTime<Utc>) {
        self.remote_online = Some(true);
        self.last_seen_online = Some(now);
        self.offline_since = None;
    }

    pub fn mark_offline(&mut self, now: DateTime<Utc>) {
        if self.remote_online != Some(false) || self.offline_since.is_none() {
            self.offline_since = Some(now);
        }
        self.remote_online = Some(false);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    Added,
    Removed,
    Clone,
    Pull,
    Error,
    Offline,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub repo_id: String,
    pub repo_name: String,
    pub kind: EventKind,
    pub message: String,
    pub commits: u32,
    pub at: DateTime<Utc>,
}

impl Event {
    pub fn new(repo_id: &str, repo_name: &str, kind: EventKind, message: String, commits: u32) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            repo_id: repo_id.to_string(),
            repo_name: repo_name.to_string(),
            kind,
            message,
            commits,
            at: Utc::now(),
        }
    }
}

/// Preferências do usuário (`settings.json`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Pasta onde novos repositórios são clonados. `None` = padrão (Documentos/SaveBeforeDeath).
    #[serde(default)]
    pub repos_dir: Option<String>,
    /// Ao fechar a janela, continua rodando na bandeja.
    #[serde(default = "yes")]
    pub close_to_tray: bool,
    /// Procura atualizações nas releases do GitHub a cada 30 min.
    #[serde(default = "yes")]
    pub auto_update: bool,
}

fn yes() -> bool {
    true
}

#[derive(Default)]
pub struct Store {
    pub repos: Vec<Repo>,
    /// Mais recentes primeiro.
    pub activity: VecDeque<Event>,
    pub settings: Settings,
}

impl Store {
    pub fn load(dir: &Path) -> Self {
        Self {
            repos: read_json(&dir.join("repos.json")).unwrap_or_default(),
            activity: read_json(&dir.join("activity.json")).unwrap_or_default(),
            settings: read_json(&dir.join("settings.json")).unwrap_or(Settings { repos_dir: None, close_to_tray: true, auto_update: true }),
        }
    }

    pub fn save(&self, dir: &Path) {
        write_json(&dir.join("repos.json"), &self.repos);
        write_json(&dir.join("activity.json"), &self.activity);
        write_json(&dir.join("settings.json"), &self.settings);
    }

    pub fn push_event(&mut self, e: Event) {
        self.activity.push_front(e);
        self.activity.truncate(MAX_EVENTS);
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            eprintln!("⚠  não foi possível ler {}: {e}", path.display());
            None
        }
    }
}

/// Escrita atômica: grava em arquivo temporário e renomeia.
fn write_json<T: Serialize>(path: &Path, value: &T) {
    let tmp = path.with_extension("json.tmp");
    let result = serde_json::to_vec_pretty(value)
        .map_err(std::io::Error::other)
        .and_then(|bytes| std::fs::write(&tmp, bytes))
        .and_then(|_| std::fs::rename(&tmp, path));
    if let Err(e) = result {
        eprintln!("⚠  falha ao salvar {}: {e}", path.display());
    }
}

/// `https://github.com/dono/projeto.git` → `projeto`
pub fn name_from_url(url: &str) -> String {
    let trimmed = url.trim_end_matches('/').trim_end_matches(".git");
    trimmed
        .rsplit(['/', ':', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("repositorio")
        .to_string()
}

/// Nome seguro para pasta.
pub fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let s = s.trim_matches(|c| c == '-' || c == '.').to_string();
    if s.is_empty() { "repositorio".into() } else { s }
}
