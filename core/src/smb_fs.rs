//! O compartilhamento do Deco via SMB (smb-rs em modo síncrono).
//!
//! Mover é um rename feito no próprio servidor (`FileRenameInformation`): nenhum dado
//! passa por aqui. Se a conexão cair (o SMB do Deco às vezes trava), reconecta e tenta
//! a operação mais uma vez; erros do servidor (ex.: arquivo em uso) não são repetidos.

use crate::config::ServerConfig;
use crate::fs::{Entry, FileWriter, Fs, FsError, FsResult};
use smb::{
    Client, ClientConfig, CreateDisposition, CreateOptions, Directory, FileAccessMask, FileAttributes,
    FileCreateArgs, FileDispositionInformation, FileFullDirectoryInformation, FileRenameInformation,
    Resource, UncPath,
};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Diferença entre a época do FILETIME (1601) e a do Unix, em ms.
const FILETIME_UNIX_OFFSET_MS: i64 = 11_644_473_600_000;
/// Tamanho dos blocos de leitura/gravação.
pub const BLOCK: usize = 1024 * 1024;

// NTSTATUS relevantes
const STATUS_ACCESS_DENIED: u32 = 0xC000_0022;
const STATUS_OBJECT_NAME_NOT_FOUND: u32 = 0xC000_0034;
const STATUS_OBJECT_NAME_COLLISION: u32 = 0xC000_0035;
const STATUS_OBJECT_PATH_NOT_FOUND: u32 = 0xC000_003A;
const STATUS_NO_SUCH_FILE: u32 = 0xC000_000F;
const STATUS_SHARING_VIOLATION: u32 = 0xC000_0043;
const STATUS_DELETE_PENDING: u32 = 0xC000_0056;
const STATUS_DISK_FULL: u32 = 0xC000_007F;
const STATUS_DIRECTORY_NOT_EMPTY: u32 = 0xC000_0101;
const STATUS_NOT_A_DIRECTORY: u32 = 0xC000_0103;
const STATUS_FILE_IS_A_DIRECTORY: u32 = 0xC000_00BA;
const STATUS_LOGON_FAILURE: u32 = 0xC000_006D;
const STATUS_BAD_NETWORK_NAME: u32 = 0xC000_00CC;

struct Conn {
    client: Client,
    share: UncPath,
}

pub struct SmbFs {
    cfg: ServerConfig,
    conn: Mutex<Option<Arc<Conn>>>,
}

fn map_err(e: smb::Error) -> FsError {
    use smb::Error as E;
    match &e {
        E::ReceivedErrorMessage(status, _) | E::UnexpectedMessageStatus(status) => match *status {
            STATUS_OBJECT_NAME_NOT_FOUND
            | STATUS_OBJECT_PATH_NOT_FOUND
            | STATUS_NO_SUCH_FILE
            | STATUS_DELETE_PENDING => FsError::NotFound,
            STATUS_OBJECT_NAME_COLLISION => FsError::Collision,
            STATUS_SHARING_VIOLATION => FsError::InUse,
            STATUS_ACCESS_DENIED => FsError::AccessDenied,
            STATUS_DISK_FULL => FsError::DiskFull,
            STATUS_DIRECTORY_NOT_EMPTY => FsError::NotEmpty,
            STATUS_NOT_A_DIRECTORY | STATUS_FILE_IS_A_DIRECTORY => {
                FsError::Other("Tipo inesperado (pasta/arquivo)".into())
            }
            STATUS_LOGON_FAILURE => FsError::Other("Usuário ou senha recusados pelo Deco".into()),
            STATUS_BAD_NETWORK_NAME => FsError::Other("Compartilhamento não encontrado no Deco".into()),
            s => FsError::Other(format!("Erro do servidor SMB 0x{s:08X}")),
        },
        _ => FsError::Connection(e.to_string()),
    }
}

impl SmbFs {
    pub fn new(cfg: ServerConfig) -> Self {
        SmbFs { cfg, conn: Mutex::new(None) }
    }

    pub fn config(&self) -> &ServerConfig {
        &self.cfg
    }

    fn open_conn(&self) -> FsResult<Arc<Conn>> {
        let mut cc = ClientConfig::default();
        cc.connection.port = self.cfg.port;
        cc.connection.allow_unsigned_guest_access = true;
        cc.connection.auth_methods.kerberos = false;
        cc.connection.auth_methods.ntlm = true;
        cc.connection.timeout = Some(Duration::from_secs(30));
        let client = Client::new(cc);
        let share = UncPath::from_str(&format!(r"\\{}\{}", self.cfg.host.trim(), self.cfg.share.trim()))
            .map_err(|e| FsError::Other(format!("Endereço inválido: {e}")))?;
        if self.cfg.user.trim().is_empty() {
            // Convidado: no smb-rs é o usuário especial "/GUEST" com senha vazia.
            client.share_connect(&share, "/GUEST", String::new()).map_err(map_err)?;
        } else {
            client.share_connect(&share, self.cfg.user.trim(), self.cfg.password.clone()).map_err(map_err)?;
        }
        Ok(Arc::new(Conn { client, share }))
    }

    fn get(&self) -> FsResult<Arc<Conn>> {
        let mut g = self.conn.lock().unwrap();
        if let Some(c) = g.as_ref() {
            return Ok(c.clone());
        }
        let c = self.open_conn()?;
        *g = Some(c.clone());
        Ok(c)
    }

    fn drop_conn(&self) {
        if let Some(c) = self.conn.lock().unwrap().take() {
            let _ = c.client.close();
        }
    }

    /// Executa; se a conexão caiu, reconecta e tenta uma vez mais.
    fn op<T>(&self, f: impl Fn(&Conn) -> FsResult<T>) -> FsResult<T> {
        match self.get().and_then(|c| f(&c)) {
            Err(FsError::Connection(_)) => {
                self.drop_conn();
                let c = self.get()?;
                f(&c)
            }
            r => r,
        }
    }
}

impl Drop for SmbFs {
    fn drop(&mut self) {
        self.drop_conn();
    }
}

impl Conn {
    fn path(&self, p: &str) -> UncPath {
        self.share.clone().with_path(p)
    }

    fn open(&self, p: &str, args: &FileCreateArgs) -> FsResult<Resource> {
        self.client.create_file(&self.path(p), args).map_err(map_err)
    }
}

fn close(r: Resource) -> FsResult<()> {
    match r {
        Resource::File(f) => f.close(),
        Resource::Directory(d) => d.close(),
        Resource::Pipe(p) => p.close(),
    }
    .map_err(map_err)
}

impl Fs for SmbFs {
    fn connect(&self) -> FsResult<()> {
        self.op(|_| Ok(()))
    }

    fn list(&self, path: &str) -> FsResult<Vec<Entry>> {
        self.op(|c| {
            let dir = match c.open(path, &FileCreateArgs::make_list_dir())? {
                Resource::Directory(d) => Arc::new(d),
                other => {
                    close(other)?;
                    return Err(FsError::NotFound);
                }
            };
            let mut out = Vec::new();
            let res = (|| {
                for e in Directory::query::<FileFullDirectoryInformation>(&dir, "*").map_err(map_err)? {
                    let e = e.map_err(map_err)?;
                    let name = e.file_name.to_string();
                    if name == "." || name == ".." {
                        continue;
                    }
                    let is_dir = e.file_attributes.directory();
                    let ft = *e.last_write_time as i64;
                    out.push(Entry {
                        name,
                        is_dir,
                        size: if is_dir { 0 } else { e.end_of_file },
                        mtime: if ft == 0 { 0 } else { ft / 10_000 - FILETIME_UNIX_OFFSET_MS },
                    });
                }
                Ok(())
            })();
            let closed = dir.close().map_err(map_err);
            res.and(closed).map(|_| out)
        })
    }

    fn stat(&self, path: &str) -> FsResult<Option<bool>> {
        self.op(|c| {
            let args = FileCreateArgs::make_open_existing(
                FileAccessMask::new().with_file_read_attributes(true).with_synchronize(true),
            );
            match c.open(path, &args) {
                Ok(r) => {
                    let is_dir = r.is_dir();
                    close(r)?;
                    Ok(Some(is_dir))
                }
                Err(FsError::NotFound) => Ok(None),
                Err(e) => Err(e),
            }
        })
    }

    fn mkdir(&self, path: &str) -> FsResult<()> {
        self.op(|c| {
            let r = c.open(
                path,
                &FileCreateArgs::make_create_new(
                    FileAttributes::new().with_directory(true),
                    CreateOptions::new().with_directory_file(true),
                ),
            )?;
            close(r)
        })
    }

    fn rename(&self, src: &str, dest: &str) -> FsResult<()> {
        self.op(|c| {
            let args = FileCreateArgs::make_open_existing(
                FileAccessMask::new()
                    .with_delete(true)
                    .with_file_read_attributes(true)
                    .with_synchronize(true),
            );
            let r = c.open(src, &args)?;
            let info = FileRenameInformation {
                replace_if_exists: false.into(),
                root_directory: 0,
                file_name: dest.into(),
            };
            let res = match &r {
                Resource::File(f) => f.set_info(info),
                Resource::Directory(d) => d.set_info(info),
                Resource::Pipe(_) => Ok(()),
            }
            .map_err(map_err);
            let closed = close(r);
            res.and(closed)
        })
    }

    fn remove_file(&self, path: &str) -> FsResult<()> {
        self.op(|c| delete(c, path, false))
    }

    fn remove_dir(&self, path: &str) -> FsResult<()> {
        self.op(|c| delete(c, path, true))
    }

    fn read(&self, path: &str) -> FsResult<Vec<u8>> {
        self.op(|c| {
            let args = FileCreateArgs::make_open_existing(FileAccessMask::new().with_generic_read(true));
            let f = match c.open(path, &args)? {
                Resource::File(f) => f,
                other => {
                    close(other)?;
                    return Err(FsError::Other("É uma pasta".into()));
                }
            };
            let size = smb::GetLen::get_len(&f).map_err(map_err)? as usize;
            let mut buf = vec![0u8; size];
            let mut pos = 0;
            let res = (|| {
                while pos < size {
                    let end = (pos + BLOCK).min(size);
                    let n = f
                        .read_block(&mut buf[pos..end], pos as u64, None, false)
                        .map_err(|e| FsError::Connection(e.to_string()))?;
                    if n == 0 {
                        break;
                    }
                    pos += n;
                }
                Ok(())
            })();
            let closed = f.close().map_err(map_err);
            res.and(closed)?;
            buf.truncate(pos);
            Ok(buf)
        })
    }

    fn create(&self, path: &str) -> FsResult<Box<dyn FileWriter>> {
        let c = self.get()?;
        let r = c.open(path, &FileCreateArgs::make_overwrite(Default::default(), Default::default()))?;
        match r {
            Resource::File(f) => Ok(Box::new(SmbWriter { file: f })),
            other => {
                close(other)?;
                Err(FsError::Other("É uma pasta".into()))
            }
        }
    }

    fn open_resume(&self, path: &str) -> FsResult<(Box<dyn FileWriter>, u64)> {
        self.op(|c| {
            let args = FileCreateArgs::make_create_new(Default::default(), Default::default())
                .with_disposition(CreateDisposition::OpenIf);
            match c.open(path, &args)? {
                Resource::File(f) => {
                    let len = smb::GetLen::get_len(&f).map_err(map_err)?;
                    Ok((Box::new(SmbWriter { file: f }) as Box<dyn FileWriter>, len))
                }
                other => {
                    close(other)?;
                    Err(FsError::Other("É uma pasta".into()))
                }
            }
        })
    }
}

fn delete(c: &Conn, path: &str, dir: bool) -> FsResult<()> {
    let mut args = FileCreateArgs::make_open_existing(FileAccessMask::new().with_delete(true));
    if dir {
        args = args.with_options(CreateOptions::new().with_directory_file(true));
    }
    let r = c.open(path, &args)?;
    let del = FileDispositionInformation { delete_pending: true.into() };
    let res = match &r {
        Resource::File(f) => f.set_info(del),
        Resource::Directory(d) => d.set_info(del),
        Resource::Pipe(_) => Ok(()),
    }
    .map_err(map_err);
    let closed = close(r);
    res.and(closed)
}

struct SmbWriter {
    file: smb::File,
}

impl FileWriter for SmbWriter {
    fn write_at(&mut self, offset: u64, data: &[u8]) -> FsResult<()> {
        let mut pos = 0;
        while pos < data.len() {
            let end = (pos + BLOCK).min(data.len());
            let n = self
                .file
                .write_block(&data[pos..end], offset + pos as u64, None)
                .map_err(|e| FsError::Connection(e.to_string()))?;
            if n == 0 {
                return Err(FsError::Connection("gravação sem progresso".into()));
            }
            pos += n;
        }
        Ok(())
    }

    fn finish(self: Box<Self>) -> FsResult<()> {
        self.file.close().map_err(map_err)
    }
}
