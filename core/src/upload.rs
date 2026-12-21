//! Envio de arquivos do PC para o HD do Deco.
//!
//! Cada arquivo é gravado como `<nome>.parcial` e só ganha o nome final no fim: o DLNA
//! nunca indexa um vídeo pela metade. Se o envio parar (cancelado, conexão caiu, app
//! fechado), a próxima tentativa continua do tamanho que o `.parcial` já tem.
//! O SMB do Deco às vezes trava por alguns segundos: falhas de conexão no meio do arquivo
//! reabrem o `.parcial` e seguem de onde o servidor parou.

use crate::fs::{Fs, FsError, FsResult};
use crate::model::{
    Area, clean_folder_name, has_problem_chars, is_hidden, is_indexed_video, join_rel, parent_share, smb_path,
};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Sufixo do arquivo enquanto está sendo enviado.
pub const PARTIAL_SUFFIX: &str = ".parcial";
/// Tamanho dos blocos lidos do PC e gravados no HD.
const CHUNK: usize = 1024 * 1024;
/// Falhas de conexão seguidas toleradas num mesmo arquivo.
const MAX_RETRIES: u32 = 5;

/// Lixo comum de downloads e de sistemas que não vale a pena mandar para o HD.
fn skip_local(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    is_hidden(name)
        || ["thumbs.db", "desktop.ini"].contains(&lower.as_str())
        || [".part", ".crdownload", ".!qb", ".tmp", PARTIAL_SUFFIX].iter().any(|s| lower.ends_with(s))
}

/// Um arquivo a enviar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadFile {
    pub src: PathBuf,
    /// Caminho de destino relativo à área (`Serie/S01/ep.mkv`).
    pub rel: String,
    pub size: u64,
}

/// O que um item (arquivo ou pasta do PC) vai virar no HD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadPlan {
    pub area: Area,
    /// Caminho de destino do item, relativo à área (já com o nome corrigido).
    pub rel: String,
    pub is_dir: bool,
    pub files: Vec<UploadFile>,
    pub total: u64,
    /// Quantos dos arquivos são vídeos (contam no limite do DLNA se a área for `Videos/`).
    pub videos: usize,
    /// Pastas que terão o nome corrigido: (nome original, nome no HD).
    pub renamed: Vec<(String, String)>,
    /// Arquivos ignorados (ocultos, downloads incompletos…).
    pub skipped: usize,
}

fn local_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn dir_name(name: &str, fix: bool, renamed: &mut Vec<(String, String)>) -> String {
    if fix && has_problem_chars(name) {
        let clean = clean_folder_name(name);
        if clean != name {
            renamed.push((name.to_string(), clean.clone()));
        }
        clean
    } else {
        name.to_string()
    }
}

/// Planeja o envio de `src` (arquivo ou pasta do PC) para `dest_rel` em `area`.
/// Com `fix_names`, as pastas perdem os caracteres que travam o DLNA (como em "Corrigir nomes").
pub fn plan(src: &Path, area: Area, dest_rel: &str, fix_names: bool) -> io::Result<UploadPlan> {
    let meta = std::fs::metadata(src)?;
    let name = local_name(src);
    let mut p = UploadPlan {
        area,
        rel: String::new(),
        is_dir: meta.is_dir(),
        files: Vec::new(),
        total: 0,
        videos: 0,
        renamed: Vec::new(),
        skipped: 0,
    };
    if meta.is_dir() {
        p.rel = join_rel(dest_rel, &dir_name(&name, fix_names, &mut p.renamed));
        let rel = p.rel.clone();
        walk_local(src, &rel, fix_names, &mut p)?;
    } else {
        p.rel = join_rel(dest_rel, &name);
        p.files.push(UploadFile { src: src.to_path_buf(), rel: p.rel.clone(), size: meta.len() });
    }
    p.total = p.files.iter().map(|f| f.size).sum();
    p.videos = p.files.iter().filter(|f| is_indexed_video(&f.rel)).count();
    Ok(p)
}

fn walk_local(dir: &Path, rel: &str, fix: bool, p: &mut UploadPlan) -> io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let ft = e.file_type()?;
        let path = e.path();
        // Segue links simbólicos (comum em pastas de downloads organizadas).
        let is_dir = if ft.is_symlink() { path.is_dir() } else { ft.is_dir() };
        if is_dir {
            if is_hidden(&name) {
                continue;
            }
            let sub = join_rel(rel, &dir_name(&name, fix, &mut p.renamed));
            walk_local(&path, &sub, fix, p)?;
        } else if skip_local(&name) {
            p.skipped += 1;
        } else {
            let size = std::fs::metadata(&path)?.len();
            p.files.push(UploadFile { src: path, rel: join_rel(rel, &name), size });
        }
    }
    Ok(())
}

/// Resultado do envio de um arquivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Uploaded,
    /// Já estava no HD com o mesmo tamanho.
    AlreadyThere,
}

fn local_err(e: io::Error) -> FsError {
    FsError::Other(format!("Erro lendo o arquivo no PC: {e}"))
}

/// Envia um arquivo. `progress` recebe quantos bytes do arquivo já estão no HD
/// (começa do que o `.parcial` já tinha). Cancelado, o `.parcial` fica para continuar depois.
pub fn send_file(
    fs: &dyn Fs,
    area: Area,
    f: &UploadFile,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64),
) -> FsResult<Sent> {
    let dest = smb_path(area, &f.rel);
    if let Some(e) = fs.entry(&dest)? {
        return if !e.is_dir && e.size == f.size { Ok(Sent::AlreadyThere) } else { Err(FsError::Collision) };
    }
    fs.mkdirs(parent_share(&dest))?;
    let partial = format!("{dest}{PARTIAL_SUFFIX}");

    let mut local = std::fs::File::open(&f.src).map_err(local_err)?;
    let mut buf = vec![0u8; CHUNK];
    let mut retries = 0;
    let (mut w, mut off) = fs.open_resume(&partial)?;
    if off > f.size {
        // Sobra de outro arquivo com o mesmo nome: recomeça.
        drop(w);
        w = fs.create(&partial)?;
        off = 0;
    }
    progress(off);
    loop {
        if cancelled() {
            let _ = w.finish();
            return Err(FsError::Cancelled);
        }
        local.seek(SeekFrom::Start(off)).map_err(local_err)?;
        let want = (f.size - off).min(CHUNK as u64) as usize;
        if want == 0 {
            break;
        }
        local.read_exact(&mut buf[..want]).map_err(|e| {
            if e.kind() == io::ErrorKind::UnexpectedEof {
                FsError::Other("O arquivo no PC mudou durante o envio".into())
            } else {
                local_err(e)
            }
        })?;
        match w.write_at(off, &buf[..want]) {
            Ok(()) => {
                off += want as u64;
                retries = 0;
                progress(off);
            }
            Err(FsError::Connection(m)) => {
                retries += 1;
                if retries > MAX_RETRIES {
                    return Err(FsError::Connection(m));
                }
                drop(w);
                std::thread::sleep(Duration::from_secs(2 * retries as u64));
                // Continua do que o servidor de fato gravou.
                let (nw, len) = fs.open_resume(&partial)?;
                w = nw;
                off = len.min(off);
            }
            Err(e) => return Err(e),
        }
    }
    w.finish()?;
    fs.rename(&partial, &dest)?;
    Ok(Sent::Uploaded)
}

/// Tamanho que já está no HD para este arquivo (enviado ou `.parcial`), para mostrar o
/// progresso de uma fila retomada antes de começar.
pub fn already_sent(fs: &dyn Fs, area: Area, f: &UploadFile) -> FsResult<u64> {
    let dest = smb_path(area, &f.rel);
    if let Some(e) = fs.entry(&dest)? {
        return Ok(if e.size == f.size { f.size } else { 0 });
    }
    Ok(fs.entry(&format!("{dest}{PARTIAL_SUFFIX}"))?.map_or(0, |e| e.size.min(f.size)))
}
