//! Configurações salvas: `config.json` na pasta de configuração do sistema
//! (ex.: `~/.config/deco-dlna-manager/`) e a senha do SMB no chaveiro do sistema
//! (Secret Service no Linux, Keychain no macOS, Credential Manager no Windows).
//! Os padrões (IP, compartilhamento, limite) vêm do `.env` no build, como no Android.

use crate::theme::ThemePref;
use deco_core::{DEFAULT_MAX_VIDEOS, ServerConfig};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const APP_DIR: &str = "deco-dlna-manager";
const KEYRING_SERVICE: &str = "deco-dlna-manager";
const KEYRING_USER: &str = "smb-password";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    host: Option<String>,
    share: Option<String>,
    user: Option<String>,
    max_videos: Option<usize>,
    theme: ThemePref,
    pending_restart: bool,
    watch_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Settings {
    /// Endereço como o usuário digita: `192.168.0.1` ou `host:porta`.
    pub host: String,
    pub share: String,
    pub user: String,
    pub password: String,
    pub max_videos: usize,
    pub theme: ThemePref,
    /// Lembrete "saia e entre de novo no app de mídia da TV" (persiste até dispensar).
    pub pending_restart: bool,
    /// Pasta do PC de onde vêm os downloads (`None` = a pasta Vídeos do sistema).
    pub watch_dir: Option<PathBuf>,
    /// Se a senha não pôde ser lida/gravada no chaveiro.
    pub keyring_error: Option<String>,
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("DECO_DESKTOP_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::config_dir().unwrap_or_else(std::env::temp_dir).join(APP_DIR))
}

pub fn cache_dir() -> PathBuf {
    std::env::var_os("DECO_DESKTOP_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join(APP_DIR))
}

fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

pub fn default_host() -> &'static str {
    env!("DEFAULT_DECO_HOST")
}

pub fn default_share() -> &'static str {
    env!("DEFAULT_DECO_SHARE")
}

pub fn default_max() -> usize {
    env!("DEFAULT_DECO_MAX_VIDEOS").parse().unwrap_or(DEFAULT_MAX_VIDEOS)
}

/// Sem chaveiro nos prints e testes (DECO_DESKTOP_NO_KEYRING=1).
fn keyring_enabled() -> bool {
    std::env::var_os("DECO_DESKTOP_NO_KEYRING").is_none()
}

fn keyring_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())
}

impl Settings {
    pub fn load() -> Settings {
        let saved: Saved = std::fs::read_to_string(config_file())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut keyring_error = None;
        let password = if keyring_enabled() {
            match keyring_entry().and_then(|e| e.get_password().map_err(|e| e.to_string())) {
                Ok(p) => p,
                Err(e) if e.contains("No matching entry") || e.contains("NoEntry") => String::new(),
                Err(e) => {
                    keyring_error = Some(e);
                    String::new()
                }
            }
        } else {
            String::new()
        };
        Settings {
            host: saved.host.unwrap_or_else(|| default_host().to_string()),
            share: saved.share.unwrap_or_else(|| default_share().to_string()),
            user: saved.user.unwrap_or_default(),
            password,
            max_videos: saved.max_videos.unwrap_or_else(default_max),
            theme: saved.theme,
            pending_restart: saved.pending_restart,
            watch_dir: saved.watch_dir,
            keyring_error,
        }
    }

    /// Pasta de downloads olhada pela página Enviar: a escolhida ou a pasta Vídeos do sistema.
    pub fn watch_dir(&self) -> Option<PathBuf> {
        self.watch_dir.clone().or_else(dirs::video_dir)
    }

    /// Grava o `config.json` (sem senha).
    pub fn save(&self) {
        let saved = Saved {
            host: Some(self.host.clone()),
            share: Some(self.share.clone()),
            user: Some(self.user.clone()),
            max_videos: Some(self.max_videos),
            theme: self.theme,
            pending_restart: self.pending_restart,
            watch_dir: self.watch_dir.clone(),
        };
        let _ = std::fs::create_dir_all(config_dir());
        let _ = std::fs::write(config_file(), serde_json::to_string_pretty(&saved).unwrap());
    }

    /// Grava ou apaga a senha no chaveiro.
    pub fn save_password(&mut self) {
        if !keyring_enabled() {
            return;
        }
        let r = keyring_entry().and_then(|e| {
            if self.password.is_empty() {
                match e.delete_credential() {
                    Ok(()) => Ok(()),
                    Err(err) if err.to_string().contains("No matching entry") => Ok(()),
                    Err(err) => Err(err.to_string()),
                }
            } else {
                e.set_password(&self.password).map_err(|e| e.to_string())
            }
        });
        self.keyring_error = r.err();
    }

    pub fn server(&self) -> ServerConfig {
        server_config(&self.host, &self.share, &self.user, &self.password, self.max_videos)
    }
}

/// Monta o `ServerConfig`, separando `host:porta` se houver.
pub fn server_config(host: &str, share: &str, user: &str, password: &str, max: usize) -> ServerConfig {
    let host = host.trim();
    let (h, port) = match host.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => match p.parse() {
            Ok(p) => (h, Some(p)),
            Err(_) => (host, None),
        },
        _ => (host, None),
    };
    ServerConfig {
        host: h.to_string(),
        share: share.trim().trim_matches(['/', '\\']).to_string(),
        user: user.trim().to_string(),
        password: password.to_string(),
        port,
        max_videos: max,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_with_port() {
        let c = server_config("127.0.0.1:4445", "/HD/", "", "", 10);
        assert_eq!((c.host.as_str(), c.port, c.share.as_str()), ("127.0.0.1", Some(4445), "HD"));
        let c = server_config(" 192.168.0.1 ", "HD", "", "", 10);
        assert_eq!((c.host.as_str(), c.port), ("192.168.0.1", None));
    }
}
