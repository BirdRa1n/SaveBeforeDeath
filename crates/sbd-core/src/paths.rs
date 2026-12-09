//! Pastas usadas pelo app e pelo CLI. As duas partes precisam chegar sempre
//! no mesmo lugar, então o cálculo fica só aqui.

use std::path::PathBuf;

/// Igual ao `id` do `nsh.json` (o teste abaixo confere).
pub const IDENTIFIER: &str = "com.savebeforedeath.desktop";
/// Igual ao `name` do `nsh.json`: nome do executável do app e da entrada de autostart.
pub const APP_NAME: &str = "SaveBeforeDeath";
/// Argumento com que o sistema abre o app ao iniciar (fica só na bandeja).
pub const MINIMIZED_ARG: &str = "--minimized";

pub fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).map(PathBuf::from)
}

/// Pasta de dados: `SBD_DATA_DIR`, ou a mesma da versão Tauri (0.x), para quem
/// atualiza manter os repositórios: `%APPDATA%\com.savebeforedeath.desktop` no
/// Windows e `~/.local/share/com.savebeforedeath.desktop` no Linux.
pub fn data_dir() -> PathBuf {
    env_path("SBD_DATA_DIR").unwrap_or_else(|| app_data_base().join(IDENTIFIER))
}

/// Pasta padrão dos clones: `SBD_REPOS_DIR` ou `Documentos/SaveBeforeDeath`.
pub fn default_repos_dir(data_dir: &std::path::Path) -> PathBuf {
    env_path("SBD_REPOS_DIR")
        .unwrap_or_else(|| documents_dir().unwrap_or_else(|| data_dir.to_path_buf()).join(APP_NAME))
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

#[cfg(test)]
mod tests {
    #[test]
    fn matches_nsh_json() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../../../nsh.json")).unwrap();
        assert_eq!(conf["id"], super::IDENTIFIER);
        assert_eq!(conf["name"], super::APP_NAME);
    }
}
