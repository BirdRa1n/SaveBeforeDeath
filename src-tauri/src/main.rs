//! SaveBeforeDeath — app desktop que mantém cópias locais de repositórios Git
//! sempre atualizadas. Roda 100% local: sem servidor, sem conta, sem nuvem.

// Sem janela de console no build de release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod git;
mod remote;
mod store;
mod sync;

use std::{path::PathBuf, sync::Arc};

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, WindowEvent,
};
use tauri_plugin_autostart::MacosLauncher;

use sync::{AppState, Shared};

const MINIMIZED_ARG: &str = "--minimized";

fn main() {
    // WebKitGTK: o renderizador DMABUF falha em várias GPUs (NVIDIA + Wayland, WSL, VMs)
    // e a janela nem aparece. Desliga por padrão, mas respeita o valor do usuário.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    tauri::Builder::default()
        // Precisa ser o primeiro plugin: uma segunda execução só traz a janela à frente.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![MINIMIZED_ARG])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();

            let data_dir = env_path("SBD_DATA_DIR").unwrap_or(app.path().app_data_dir()?);
            // Documentos/SaveBeforeDeath. No Linux sem pastas XDG configuradas
            // não há "Documentos": usa ~/SaveBeforeDeath em vez da pasta de dados (oculta).
            let default_repos_dir = env_path("SBD_REPOS_DIR").unwrap_or_else(|| {
                app.path()
                    .document_dir()
                    .or_else(|_| app.path().home_dir())
                    .unwrap_or_else(|_| data_dir.clone())
                    .join("SaveBeforeDeath")
            });
            std::fs::create_dir_all(&data_dir)?;
            std::fs::create_dir_all(&default_repos_dir)?;

            let state: Shared = Arc::new(AppState::new(data_dir, default_repos_dir));
            app.manage(state);

            build_tray(&handle)?;

            // Iniciado junto com o sistema (autostart) → fica só na bandeja.
            if !std::env::args().any(|a| a == MINIMIZED_ARG) {
                show_main(&handle);
            }

            tauri::async_runtime::spawn(sync::scheduler(handle.clone()));
            tauri::async_runtime::spawn(async move { sync::notify(&handle).await });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                // try_read: nunca travar a thread da interface esperando o lock.
                let to_tray =
                    app.state::<Shared>().store.try_read().map(|s| s.settings.close_to_tray).unwrap_or(true);
                if to_tray {
                    // Continua sincronizando em segundo plano.
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    app.exit(0);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::git_version,
            commands::check_git,
            commands::open_git_download,
            commands::inspect_remote,
            commands::create_repo,
            commands::update_repo,
            commands::delete_repo,
            commands::sync_repo,
            commands::sync_all,
            commands::pick_folder,
            commands::open_folder,
            commands::set_settings,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o SaveBeforeDeath");
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).map(PathBuf::from)
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Abrir SaveBeforeDeath", true, None::<&str>)?;
    let sync_all = MenuItem::with_id(app, "sync_all", "Sincronizar tudo agora", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &sync_all, &sep, &quit])?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("SaveBeforeDeath")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "sync_all" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    sync::sync_all(&app).await;
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
