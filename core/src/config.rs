//! Configuração do servidor. Os padrões vêm do `.env` da raiz do repo ou de variáveis
//! de ambiente `DECO_*` (que têm prioridade), igual ao app Android e ao script.
//! Usuário e senha nunca vêm daí: são informados só no app.

use crate::model::DEFAULT_MAX_VIDEOS;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerConfig {
    pub host: String,
    pub share: String,
    /// Vazio = convidado. Aceita `DOMINIO\usuario`.
    pub user: String,
    pub password: String,
    /// Porta SMB; `None` = 445.
    pub port: Option<u16>,
    pub max_videos: usize,
}

impl ServerConfig {
    pub fn is_complete(&self) -> bool {
        !self.host.trim().is_empty() && !self.share.trim().is_empty()
    }

    /// Identifica o servidor no nome do cache local.
    pub fn cache_key(&self) -> String {
        format!("{}/{}", self.host, self.share)
    }

    /// Padrões a partir de um `.env` (se existir) e das variáveis de ambiente.
    pub fn defaults_from_env(dotenv: Option<&Path>) -> ServerConfig {
        let file = dotenv
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|s| parse_dotenv(&s))
            .unwrap_or_default();
        let get = |k: &str| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| file.get(k).cloned())
                .unwrap_or_default()
        };
        ServerConfig {
            host: get("DECO_HOST"),
            share: get("DECO_SHARE"),
            user: String::new(),
            password: String::new(),
            port: get("DECO_PORT").parse().ok(),
            max_videos: get("DECO_MAX_VIDEOS").parse().unwrap_or(DEFAULT_MAX_VIDEOS),
        }
    }
}

/// `CHAVE=valor` por linha; ignora comentários e aspas em volta do valor.
pub fn parse_dotenv(s: &str) -> HashMap<String, String> {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("export ").unwrap_or(l).split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').trim_matches('\'').to_string()))
        .collect()
}
