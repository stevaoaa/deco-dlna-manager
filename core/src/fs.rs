//! Acesso ao compartilhamento. Todos os caminhos são *share paths* (`Videos\Serie\S01`).
//!
//! Duas implementações: [`crate::smb_fs::SmbFs`] (o Deco, via SMB) e [`LocalFs`]
//! (uma pasta local: HD montado no PC ou pasta temporária dos testes).

use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Última modificação, em ms desde 1970.
    pub mtime: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsError {
    NotFound,
    /// Já existe um item com esse nome no destino.
    Collision,
    /// Arquivo aberto no Deco (alguém assistindo?).
    InUse,
    AccessDenied,
    DiskFull,
    NotEmpty,
    /// A conexão caiu ou não respondeu.
    Connection(String),
    Cancelled,
    Other(String),
}

impl FsError {
    /// Motivo legível, mostrado ao lado do item que falhou.
    pub fn reason(&self) -> String {
        match self {
            FsError::NotFound => "Não encontrado no HD (rode um novo scan)".into(),
            FsError::Collision => "Já existe um item com esse nome no destino".into(),
            FsError::InUse => "Em uso no Deco (alguém assistindo?)".into(),
            FsError::AccessDenied => "Sem permissão no compartilhamento".into(),
            FsError::DiskFull => "HD cheio".into(),
            FsError::NotEmpty => "A pasta não está vazia".into(),
            FsError::Connection(_) => "Conexão com o Deco caiu".into(),
            FsError::Cancelled => "Cancelado".into(),
            FsError::Other(m) => m.clone(),
        }
    }
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FsError::Connection(d) => write!(f, "{} ({d})", self.reason()),
            _ => f.write_str(&self.reason()),
        }
    }
}

impl std::error::Error for FsError {}

pub type FsResult<T> = Result<T, FsError>;

/// Destino de uma gravação em blocos (envio de arquivos grandes).
pub trait FileWriter: Send {
    fn write_at(&mut self, offset: u64, data: &[u8]) -> FsResult<()>;
    fn finish(self: Box<Self>) -> FsResult<()>;
}

pub trait Fs: Send + Sync {
    /// Conecta (ou confere o acesso). As outras operações também conectam sob demanda.
    fn connect(&self) -> FsResult<()>;
    fn list(&self, path: &str) -> FsResult<Vec<Entry>>;
    /// `None` se não existe; `Some(true)` se é pasta.
    fn stat(&self, path: &str) -> FsResult<Option<bool>>;
    fn mkdir(&self, path: &str) -> FsResult<()>;
    /// Move/renomeia dentro do compartilhamento, sem copiar dados. Nunca sobrescreve.
    fn rename(&self, src: &str, dest: &str) -> FsResult<()>;
    fn remove_file(&self, path: &str) -> FsResult<()>;
    /// Remove uma pasta vazia.
    fn remove_dir(&self, path: &str) -> FsResult<()>;
    fn read(&self, path: &str) -> FsResult<Vec<u8>>;
    /// Cria ou sobrescreve o arquivo.
    fn create(&self, path: &str) -> FsResult<Box<dyn FileWriter>>;
    /// Abre para continuar gravando (cria se não existe, sem truncar) e diz o tamanho atual.
    fn open_resume(&self, path: &str) -> FsResult<(Box<dyn FileWriter>, u64)>;

    // ── Derivadas ──

    fn list_or_none(&self, path: &str) -> FsResult<Option<Vec<Entry>>> {
        match self.list(path) {
            Ok(l) => Ok(Some(l)),
            Err(FsError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn exists(&self, path: &str) -> FsResult<bool> {
        Ok(self.stat(path)?.is_some())
    }

    /// A entrada `path` (tamanho, data), lendo a pasta-mãe. `None` se não existe.
    fn entry(&self, path: &str) -> FsResult<Option<Entry>> {
        let (parent, name) = match path.rsplit_once('\\') {
            Some((p, n)) => (p, n),
            None => ("", path),
        };
        Ok(self.list_or_none(parent)?.and_then(|l| l.into_iter().find(|e| e.name.eq_ignore_ascii_case(name))))
    }

    fn is_dir(&self, path: &str) -> FsResult<bool> {
        Ok(self.stat(path)? == Some(true))
    }

    fn mkdirs(&self, path: &str) -> FsResult<()> {
        let mut cur = String::new();
        for seg in path.split('\\').filter(|s| !s.is_empty()) {
            if !cur.is_empty() {
                cur.push('\\');
            }
            cur.push_str(seg);
            if !self.exists(&cur)? {
                match self.mkdir(&cur) {
                    Ok(()) | Err(FsError::Collision) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(())
    }

    fn read_text(&self, path: &str) -> FsResult<Option<String>> {
        match self.read(path) {
            Ok(b) => String::from_utf8(b).map(Some).map_err(|e| FsError::Other(e.to_string())),
            Err(FsError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn write_all(&self, path: &str, data: &[u8]) -> FsResult<()> {
        let mut w = self.create(path)?;
        w.write_at(0, data)?;
        w.finish()
    }
}

// ── Pasta local ────────────────────────────────────────────────

/// O compartilhamento como uma pasta local (ex.: o HD montado em `/mnt/deco`, ou um tempdir).
pub struct LocalFs {
    root: PathBuf,
}

impl LocalFs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        LocalFs { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn p(&self, path: &str) -> PathBuf {
        let mut p = self.root.clone();
        for seg in path.split('\\').filter(|s| !s.is_empty()) {
            p.push(seg);
        }
        p
    }
}

fn io_err(e: io::Error) -> FsError {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound => FsError::NotFound,
        AlreadyExists => FsError::Collision,
        PermissionDenied => FsError::AccessDenied,
        DirectoryNotEmpty => FsError::NotEmpty,
        StorageFull => FsError::DiskFull,
        _ => FsError::Other(e.to_string()),
    }
}

fn mtime_ms(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

impl Fs for LocalFs {
    fn connect(&self) -> FsResult<()> {
        if self.root.is_dir() { Ok(()) } else { Err(FsError::NotFound) }
    }

    fn list(&self, path: &str) -> FsResult<Vec<Entry>> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(self.p(path)).map_err(io_err)? {
            let e = e.map_err(io_err)?;
            let m = e.metadata().map_err(io_err)?;
            out.push(Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                is_dir: m.is_dir(),
                size: if m.is_dir() { 0 } else { m.len() },
                mtime: mtime_ms(&m),
            });
        }
        Ok(out)
    }

    fn stat(&self, path: &str) -> FsResult<Option<bool>> {
        match std::fs::metadata(self.p(path)) {
            Ok(m) => Ok(Some(m.is_dir())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_err(e)),
        }
    }

    fn mkdir(&self, path: &str) -> FsResult<()> {
        std::fs::create_dir(self.p(path)).map_err(io_err)
    }

    fn rename(&self, src: &str, dest: &str) -> FsResult<()> {
        let (s, d) = (self.p(src), self.p(dest));
        // std::fs::rename sobrescreve no Unix; no SMB o rename falha se o destino existe.
        if d.symlink_metadata().is_ok() {
            return Err(FsError::Collision);
        }
        if s.symlink_metadata().is_err() {
            return Err(FsError::NotFound);
        }
        std::fs::rename(s, d).map_err(io_err)
    }

    fn remove_file(&self, path: &str) -> FsResult<()> {
        std::fs::remove_file(self.p(path)).map_err(io_err)
    }

    fn remove_dir(&self, path: &str) -> FsResult<()> {
        std::fs::remove_dir(self.p(path)).map_err(io_err)
    }

    fn read(&self, path: &str) -> FsResult<Vec<u8>> {
        let mut f = std::fs::File::open(self.p(path)).map_err(io_err)?;
        let mut v = Vec::new();
        f.read_to_end(&mut v).map_err(io_err)?;
        Ok(v)
    }

    fn create(&self, path: &str) -> FsResult<Box<dyn FileWriter>> {
        let f = std::fs::File::create(self.p(path)).map_err(io_err)?;
        Ok(Box::new(LocalWriter(f)))
    }

    fn open_resume(&self, path: &str) -> FsResult<(Box<dyn FileWriter>, u64)> {
        let f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.p(path))
            .map_err(io_err)?;
        let len = f.metadata().map_err(io_err)?.len();
        Ok((Box::new(LocalWriter(f)), len))
    }
}

struct LocalWriter(std::fs::File);

impl FileWriter for LocalWriter {
    fn write_at(&mut self, offset: u64, data: &[u8]) -> FsResult<()> {
        use std::io::{Seek, SeekFrom};
        self.0.seek(SeekFrom::Start(offset)).map_err(io_err)?;
        self.0.write_all(data).map_err(io_err)
    }

    fn finish(mut self: Box<Self>) -> FsResult<()> {
        self.0.flush().map_err(io_err)
    }
}
