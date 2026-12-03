//! `cargo run`: roda o app direto no backend nativo (Win32 no Windows, GTK 4 no Linux).
//! O `nsh package` gera o próprio executável.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;
#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn main() -> impl std::process::Termination {
    env_logger::init();
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<save_before_death::App>()),
        platform::AppOptions {
            title: "SaveBeforeDeath".to_owned(),
            app_id: "com.savebeforedeath.desktop".to_owned(),
            size: (1100, 760),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
compile_error!("O SaveBeforeDeath roda no Windows e no Linux.");
