//! `cargo run`: roda o app direto no backend Win32 (o `nsh package` gera o próprio executável).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
fn main() -> impl std::process::Termination {
    use nsh_platform_windows as platform;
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

#[cfg(not(target_os = "windows"))]
compile_error!("O SaveBeforeDeath é só para Windows.");
