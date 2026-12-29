//! Núcleo do Deco DLNA Manager: o mesmo comportamento do app Android e do script de PC,
//! sem nenhuma UI, para servir ao app desktop (GPUI) e, no futuro, a outras plataformas.
//!
//! - [`model`]: áreas, caminhos, regras de nome e o índice em memória;
//! - [`fs`]: a trait [`fs::Fs`] e a implementação em pasta local;
//! - [`mkv`]: legenda PT-BR como padrão nos MKVs do PC (MKVToolNix);
//! - [`smb_fs`]: o compartilhamento do Deco via SMB (feature `smb`);
//! - [`repo`]: scan, mostrar/ocultar, corrigir/desfazer nomes e reset;
//! - [`suggest`]: pasta de destino sugerida pelo nome do download;
//! - [`upload`]: envio de arquivos do PC para o HD (`.parcial`, retomada).

pub mod config;
pub mod fs;
pub mod mkv;
pub mod model;
pub mod repo;
#[cfg(feature = "smb")]
pub mod smb_fs;
pub mod suggest;
pub mod upload;

pub use config::ServerConfig;
pub use fs::{Entry, Fs, FsError, FsResult, LocalFs};
pub use model::*;
pub use repo::{DecoRepo, ItemError, ItemResult, RenamePlan, ScanProgress, UnfixEntry};
#[cfg(feature = "smb")]
pub use smb_fs::SmbFs;
