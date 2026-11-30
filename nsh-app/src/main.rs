//! Piloto do SaveBeforeDeath sobre o nsh: roda direto no backend Win32.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
fn main() -> impl std::process::Termination {
    use nsh_platform_windows as platform;
    env_logger::init();
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<nsh_app_savebeforedeath::App>()),
        platform::AppOptions {
            title: "SaveBeforeDeath (nsh)".to_owned(),
            app_id: "com.savebeforedeath.nsh-pilot".to_owned(),
            size: (1100, 760),
            ..Default::default()
        },
    )
}

#[cfg(not(target_os = "windows"))]
compile_error!("O piloto, como o app Tauri, é só para Windows.");
