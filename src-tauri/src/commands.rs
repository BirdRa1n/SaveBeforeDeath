//! Comandos chamados pela interface (`window.__TAURI__.core.invoke`).

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_opener::OpenerExt as _;

use crate::{
    git,
    store::{self, Event, EventKind, Repo},
    sync::{self, Shared},
};

type CmdResult<T> = Result<T, String>;

#[tauri::command]
pub async fn get_state(app: AppHandle, state: State<'_, Shared>) -> CmdResult<Value> {
    let repos_dir = state.repos_dir().await;
    let store = state.store.read().await;
    Ok(json!({
        "repos": store.repos,
        "activity": store.activity,
        "info": {
            "repos_dir": repos_dir.display().to_string(),
            "default_repos_dir": state.default_repos_dir.display().to_string(),
            "data_dir": state.data_dir.display().to_string(),
            "version": app.package_info().version.to_string(),
            "close_to_tray": store.settings.close_to_tray,
            "autostart": app.autolaunch().is_enabled().unwrap_or(false),
        }
    }))
}

#[tauri::command]
pub async fn git_version() -> CmdResult<String> {
    git::version().await
}

/// Verifica se o git está instalado. Sem ele a interface bloqueia o uso.
#[tauri::command]
pub async fn check_git() -> CmdResult<Value> {
    let version = git::check().await;
    Ok(json!({
        "installed": version.is_some(),
        "version": version,
        "download_url": git::DOWNLOAD_URL,
    }))
}

/// Abre a página de download do Git no navegador padrão.
#[tauri::command]
pub async fn open_git_download(app: AppHandle) -> CmdResult<()> {
    app.opener().open_url(git::DOWNLOAD_URL, None::<&str>).map_err(|e| e.to_string())
}

/// Consulta a origin antes do cadastro (plataforma, branches, descrição…).
#[tauri::command]
pub async fn inspect_remote(state: State<'_, Shared>, url: String) -> CmdResult<Value> {
    let url = url.trim().to_string();
    validate_url(&url)?;
    let info = crate::remote::inspect(&url).await;
    let registered = state.store.read().await.repos.iter().find(|r| r.url == url).map(|r| r.name.clone());
    let mut v = serde_json::to_value(info).map_err(|e| e.to_string())?;
    v["registered_as"] = json!(registered);
    Ok(v)
}

#[derive(Deserialize)]
pub struct CreateRepo {
    url: String,
    name: Option<String>,
    description: Option<String>,
    branch: Option<String>,
    path: Option<String>,
    interval_minutes: Option<u64>,
}

#[tauri::command]
pub async fn create_repo(app: AppHandle, state: State<'_, Shared>, input: CreateRepo) -> CmdResult<Repo> {
    require_git()?;
    let url = input.url.trim().to_string();
    if url.is_empty() {
        return Err("Informe a URL do repositório".into());
    }
    validate_url(&url)?;
    let name = clean(input.name).unwrap_or_else(|| store::name_from_url(&url));
    let branch = clean(input.branch);
    validate_branch(branch.as_deref())?;
    let interval = input.interval_minutes.unwrap_or(15).clamp(1, 7 * 24 * 60);
    let repos_dir = state.repos_dir().await;

    let repo = {
        let mut store = state.store.write().await;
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
        store.repos.push(repo.clone());
        store.save(&state.data_dir);
        repo
    };

    tauri::async_runtime::spawn(sync::sync_repo(app, repo.id.clone()));
    Ok(repo)
}

#[derive(Deserialize)]
pub struct UpdateRepo {
    name: Option<String>,
    description: Option<String>,
    url: Option<String>,
    branch: Option<String>,
    interval_minutes: Option<u64>,
    paused: Option<bool>,
}

#[tauri::command]
pub async fn update_repo(app: AppHandle, state: State<'_, Shared>, id: String, input: UpdateRepo) -> CmdResult<Repo> {
    let out = {
        let mut store = state.store.write().await;
        let repo = store.repos.iter_mut().find(|r| r.id == id).ok_or("Repositório não encontrado")?;
        if let Some(name) = clean(input.name) {
            repo.name = name;
        }
        if let Some(d) = input.description {
            repo.description = clean(Some(d));
        }
        if let Some(url) = clean(input.url) {
            validate_url(&url)?;
            repo.url = url;
        }
        if let Some(b) = input.branch {
            let b = clean(Some(b));
            validate_branch(b.as_deref())?;
            repo.branch = b;
        }
        if let Some(i) = input.interval_minutes {
            repo.interval_minutes = i.clamp(1, 7 * 24 * 60);
        }
        if let Some(p) = input.paused {
            repo.paused = p;
        }
        let out = repo.clone();
        store.save(&state.data_dir);
        out
    };
    sync::notify(&app).await;
    Ok(out)
}

#[tauri::command]
pub async fn delete_repo(app: AppHandle, state: State<'_, Shared>, id: String, delete_files: bool) -> CmdResult<bool> {
    let removed = {
        let mut store = state.store.write().await;
        let idx = store.repos.iter().position(|r| r.id == id).ok_or("Repositório não encontrado")?;
        let removed = store.repos.remove(idx);
        store.push_event(Event::new(&removed.id, &removed.name, EventKind::Removed, "Repositório removido".into(), 0));
        store.save(&state.data_dir);
        removed
    };

    let mut files_deleted = false;
    if delete_files {
        let path = PathBuf::from(&removed.path);
        // Por segurança só apaga uma pasta que seja de fato um repositório git.
        if path.join(".git").exists() {
            files_deleted = git::force_remove(&path).await;
        }
    }
    sync::notify(&app).await;
    Ok(files_deleted)
}

#[tauri::command]
pub async fn sync_repo(app: AppHandle, state: State<'_, Shared>, id: String) -> CmdResult<()> {
    require_git()?;
    if !state.store.read().await.repos.iter().any(|r| r.id == id) {
        return Err("Repositório não encontrado".into());
    }
    tauri::async_runtime::spawn(sync::sync_repo(app, id));
    Ok(())
}

#[tauri::command]
pub async fn sync_all(app: AppHandle) -> CmdResult<usize> {
    require_git()?;
    Ok(sync::sync_all(&app).await)
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle, title: Option<String>) -> CmdResult<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file();
    if let Some(t) = title {
        dialog = dialog.set_title(t);
    }
    dialog.pick_folder(move |p| {
        let _ = tx.send(p);
    });
    let picked = rx.await.map_err(|e| e.to_string())?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

/// Abre uma pasta no gerenciador de arquivos do sistema. Só aceita pastas conhecidas pelo app.
#[tauri::command]
pub async fn open_folder(app: AppHandle, state: State<'_, Shared>, path: String) -> CmdResult<()> {
    let known = {
        let store = state.store.read().await;
        store.repos.iter().any(|r| r.path == path)
    } || Path::new(&path) == state.data_dir
        || Path::new(&path) == state.repos_dir().await;
    if !known {
        return Err("Pasta desconhecida".into());
    }
    if !Path::new(&path).exists() {
        return Err("A pasta ainda não existe".into());
    }
    app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
pub struct SettingsInput {
    /// `Some("")` volta para a pasta padrão.
    repos_dir: Option<String>,
    close_to_tray: Option<bool>,
    autostart: Option<bool>,
}

#[tauri::command]
pub async fn set_settings(app: AppHandle, state: State<'_, Shared>, input: SettingsInput) -> CmdResult<()> {
    {
        let mut store = state.store.write().await;
        if let Some(dir) = input.repos_dir {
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
        }
        if let Some(v) = input.close_to_tray {
            store.settings.close_to_tray = v;
        }
        store.save(&state.data_dir);
    }
    if let Some(on) = input.autostart {
        let al = app.autolaunch();
        let r = if on { al.enable() } else { al.disable() };
        r.map_err(|e| format!("Não foi possível alterar a inicialização automática: {e}"))?;
    }
    sync::notify(&app).await;
    Ok(())
}

// ───────────────────────── helpers ─────────────────────────

fn require_git() -> CmdResult<()> {
    if git::is_available() {
        Ok(())
    } else {
        Err("Git não encontrado. Instale o Git para usar o SaveBeforeDeath.".into())
    }
}

fn clean(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn validate_url(url: &str) -> CmdResult<()> {
    if url.starts_with('-') || url.contains(char::is_whitespace) || url.contains("::") {
        return Err("URL inválida".into());
    }
    Ok(())
}

fn validate_branch(b: Option<&str>) -> CmdResult<()> {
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
