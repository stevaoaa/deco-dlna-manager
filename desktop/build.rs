//! Padrões da tela de Configurações, como o BuildConfig do app Android: vêm do `.env`
//! da raiz do repo ou de variáveis de ambiente `DECO_*` (que têm prioridade).
//! Usuário e senha nunca entram no build.

use std::collections::HashMap;

fn main() {
    let dotenv = concat!(env!("CARGO_MANIFEST_DIR"), "/../.env");
    println!("cargo:rerun-if-changed={dotenv}");
    let file: HashMap<String, String> = std::fs::read_to_string(dotenv)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        .collect();
    for key in ["DECO_HOST", "DECO_SHARE", "DECO_MAX_VIDEOS"] {
        println!("cargo:rerun-if-env-changed={key}");
        let v = std::env::var(key)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| file.get(key).cloned())
            .unwrap_or_default();
        println!("cargo:rustc-env=DEFAULT_{key}={v}");
    }
}
