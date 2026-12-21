//! Port do `DecoRepo.kt` (que por sua vez porta o `deco-manager.py`).
//!
//! Mantém um índice em memória com todos os vídeos de `Videos/` e `.Arquivo/`: navegar
//! entre níveis não acessa a rede, e depois de cada operação só as pastas afetadas são
//! relidas. Nada aqui é thread-safe: quem usa serializa as chamadas (uma thread de fundo).

use crate::fs::{Entry, Fs, FsError, FsResult};
use crate::model::*;
use indexmap::IndexMap;
use std::collections::HashSet;
use std::fmt;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Falha de uma operação de item, com o motivo legível (vai para a lista de execução).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemError(pub String);

impl fmt::Display for ItemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ItemError {}

impl From<FsError> for ItemError {
    fn from(e: FsError) -> Self {
        ItemError(e.reason())
    }
}

pub type ItemResult = Result<(), ItemError>;

fn fail(reason: impl Into<String>) -> ItemResult {
    Err(ItemError(reason.into()))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanProgress {
    pub dirs: usize,
    pub videos: usize,
}

/// Renomeação planejada (share paths).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePlan {
    pub old_path: String,
    pub new_path: String,
}

impl RenamePlan {
    pub fn old_name(&self) -> &str {
        base_name(&self.old_path)
    }
    pub fn new_name(&self) -> &str {
        base_name(&self.new_path)
    }
}

/// Entrada do mapa de renomeações a desfazer (share paths).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnfixEntry {
    pub new_path: String,
    pub old_path: String,
    /// Se a pasta renomeada existia quando o plano foi feito.
    pub exists: bool,
}

pub struct DecoRepo {
    fs: Box<dyn Fs>,
    cache_key: String,
    data_dir: Option<PathBuf>,
    index: Option<MediaIndex>,
    rename_map: IndexMap<String, String>,
    /// Motivo da última falha de mover dentro de uma mescla.
    last_error: Option<String>,
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// FNV-1a: nome de arquivo estável para o cache de cada servidor.
fn stable_hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Lista a pasta; `None` se não existe ou o servidor recusou. Queda de conexão vira erro.
fn ls(fs: &dyn Fs, path: &str) -> FsResult<Option<Vec<Entry>>> {
    match fs.list(path) {
        Ok(l) => Ok(Some(l)),
        Err(e @ (FsError::Connection(_) | FsError::Cancelled)) => Err(e),
        Err(_) => Ok(None),
    }
}

/// Percorre area/rel acumulando vídeos e pastas. Com `prune` remove pastas vazias
/// (ou só com arquivos ocultos), como o `prune_empty_dirs` do script.
/// Retorna se a pasta tem conteúdo "real".
#[allow(clippy::too_many_arguments)]
fn walk(
    fs: &dyn Fs,
    area: Area,
    rel: &str,
    files: &mut Vec<VideoFile>,
    dirs: &mut HashSet<DirRef>,
    prune: bool,
    cancelled: &dyn Fn() -> bool,
    on_dir: &mut dyn FnMut(usize),
) -> FsResult<bool> {
    if cancelled() {
        return Err(FsError::Cancelled);
    }
    let path = smb_path(area, rel);
    let Some(entries) = ls(fs, &path)? else { return Ok(true) };
    on_dir(files.len());
    let mut has_content = false;
    let mut hidden = Vec::new();
    for e in entries {
        let child = join_rel(rel, &e.name);
        if e.is_dir {
            dirs.insert(DirRef::new(area, child.clone()));
            if walk(fs, area, &child, files, dirs, prune, cancelled, on_dir)? {
                has_content = true;
            }
        } else {
            if is_hidden(&e.name) {
                hidden.push(e.name.clone());
            } else {
                has_content = true;
            }
            if is_indexed_video(&child) {
                files.push(VideoFile { area, rel: child, size: e.size, mtime: e.mtime });
            }
        }
    }
    if prune && !rel.is_empty() && !has_content {
        for h in &hidden {
            let _ = fs.remove_file(&join_share(&path, h));
        }
        if fs.remove_dir(&path).is_ok() {
            dirs.remove(&DirRef::new(area, rel));
            files.retain(|f| !(f.area == area && f.parent() == rel));
            return Ok(false);
        }
        return Ok(true);
    }
    Ok(has_content)
}

fn add_dir_chain(dirs: &mut HashSet<DirRef>, area: Area, rel: &str) {
    let mut r = rel;
    while !r.is_empty() {
        dirs.insert(DirRef::new(area, r));
        r = parent_rel(r);
    }
}

impl DecoRepo {
    /// `data_dir`: onde guardar o cache do índice (`None` = sem cache).
    pub fn new(fs: Box<dyn Fs>, cache_key: impl Into<String>, data_dir: Option<PathBuf>) -> Self {
        DecoRepo {
            fs,
            cache_key: cache_key.into(),
            data_dir,
            index: None,
            rename_map: IndexMap::new(),
            last_error: None,
        }
    }

    pub fn fs(&self) -> &dyn Fs {
        self.fs.as_ref()
    }

    pub fn index(&self) -> Option<&MediaIndex> {
        self.index.as_ref()
    }

    /// Mapa de renomeações (caminhos no formato do PC: `/mnt/deco/...`), novo → original.
    pub fn rename_map(&self) -> &IndexMap<String, String> {
        &self.rename_map
    }

    // ── Cache local ──────────────────────────────────────────────

    fn index_file(&self) -> Option<PathBuf> {
        self.data_dir.as_ref().map(|d| d.join(format!("index-{:016x}.json", stable_hash(&self.cache_key))))
    }

    pub fn load_cache(&mut self) -> Option<&MediaIndex> {
        self.index = self
            .index_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| MediaIndex::from_json(&s));
        self.index.as_ref()
    }

    /// Grava o índice no cache (chame no fim de uma sequência de operações).
    pub fn persist(&self) {
        if let (Some(f), Some(idx)) = (self.index_file(), &self.index) {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(f, idx.to_json());
        }
    }

    // ── Scan ─────────────────────────────────────────────────────

    /// Scan completo das duas áreas, removendo pastas vazias pelo caminho.
    pub fn full_scan(
        &mut self,
        cancelled: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(ScanProgress),
    ) -> FsResult<&MediaIndex> {
        let fs = self.fs.as_ref();
        fs.connect()?;
        if !fs.exists(Area::Videos.root())? && !fs.exists(Area::Arquivo.root())? {
            return Err(FsError::Other(
                "Não encontrei as pastas Videos/ nem .Arquivo/ no compartilhamento".into(),
            ));
        }
        fs.mkdirs(Area::Videos.root())?;

        let mut files = Vec::new();
        let mut dirs = HashSet::new();
        let mut n_dirs = 0usize;
        for area in Area::ALL {
            if !fs.exists(area.root())? {
                continue;
            }
            walk(fs, area, "", &mut files, &mut dirs, true, cancelled, &mut |videos| {
                n_dirs += 1;
                if n_dirs.is_multiple_of(5) {
                    progress(ScanProgress { dirs: n_dirs, videos });
                }
            })?;
        }
        progress(ScanProgress { dirs: n_dirs, videos: files.len() });
        self.rename_map = self.load_rename_map();
        self.index = Some(MediaIndex { files, dirs, scanned_at: now_ms() });
        self.persist();
        Ok(self.index.as_ref().unwrap())
    }

    // ── Atualizações parciais do índice ──────────────────────────

    /// Aplica `f` ao índice (se houver), com acesso ao fs.
    fn update_index(
        &mut self,
        f: impl FnOnce(&dyn Fs, &mut Vec<VideoFile>, &mut HashSet<DirRef>) -> FsResult<()>,
    ) -> FsResult<()> {
        let Some(mut idx) = self.index.take() else { return Ok(()) };
        let r = f(self.fs.as_ref(), &mut idx.files, &mut idx.dirs);
        self.index = Some(idx);
        r
    }

    /// Atualiza o índice depois de um envio para `rel` em `area`: relê a pasta enviada
    /// (ou os soltos da pasta onde o arquivo caiu) e grava o cache.
    pub fn refresh_uploaded(&mut self, area: Area, rel: &str, is_dir: bool) -> FsResult<()> {
        self.update_index(|_, _, dirs| {
            let mut p = parent_rel(rel);
            while !p.is_empty() {
                dirs.insert(DirRef::new(area, p));
                p = parent_rel(p);
            }
            Ok(())
        })?;
        if is_dir {
            self.refresh_subtree(rel)?
        } else {
            self.refresh_loose(parent_rel(rel))?
        }
        self.persist();
        Ok(())
    }

    /// Relê a pasta `rel` inteira nas duas áreas.
    fn refresh_subtree(&mut self, rel: &str) -> FsResult<()> {
        self.update_index(|fs, files, dirs| {
            let pre = format!("{rel}/");
            files.retain(|f| !f.rel.starts_with(&pre));
            dirs.retain(|d| !(d.rel == rel || d.rel.starts_with(&pre)));
            for a in Area::ALL {
                if fs.is_dir(&smb_path(a, rel))? {
                    dirs.insert(DirRef::new(a, rel));
                    walk(fs, a, rel, files, dirs, false, &|| false, &mut |_| {})?;
                }
            }
            Ok(())
        })
    }

    /// Relê só os vídeos soltos de `rel` nas duas áreas.
    fn refresh_loose(&mut self, rel: &str) -> FsResult<()> {
        self.update_index(|fs, files, _| {
            files.retain(|f| f.parent() != rel);
            for a in Area::ALL {
                let Some(entries) = ls(fs, &smb_path(a, rel))? else { continue };
                for e in entries {
                    let child = join_rel(rel, &e.name);
                    if !e.is_dir && is_indexed_video(&child) {
                        files.push(VideoFile {
                            area: a,
                            rel: child,
                            size: e.size,
                            mtime: e.mtime,
                        });
                    }
                }
            }
            Ok(())
        })
    }

    fn rename_prefix_in_index(&mut self, area: Area, old_rel: &str, new_rel: &str) {
        let _ = self.update_index(|_, files, dirs| {
            let pre = format!("{old_rel}/");
            for f in files.iter_mut() {
                if f.area == area && f.rel.starts_with(&pre) {
                    f.rel = format!("{new_rel}/{}", &f.rel[pre.len()..]);
                }
            }
            let changed: Vec<DirRef> = dirs
                .iter()
                .filter(|d| d.area == area && (d.rel == old_rel || d.rel.starts_with(&pre)))
                .cloned()
                .collect();
            for d in changed {
                dirs.remove(&d);
                dirs.insert(DirRef::new(area, format!("{new_rel}{}", &d.rel[old_rel.len()..])));
            }
            Ok(())
        });
    }

    /// Sobe a partir de area/rel removendo pastas que ficaram vazias (ou só com ocultos).
    fn prune_up(&mut self, area: Area, rel: &str) -> FsResult<()> {
        let fs = self.fs.as_ref();
        let mut r = rel.to_string();
        let mut removed = Vec::new();
        while !r.is_empty() {
            let p = smb_path(area, &r);
            let Some(entries) = ls(fs, &p)? else { break };
            if entries.iter().any(|e| e.is_dir || !is_hidden(&e.name)) {
                break;
            }
            for e in &entries {
                let _ = fs.remove_file(&join_share(&p, &e.name));
            }
            if fs.remove_dir(&p).is_err() {
                break;
            }
            removed.push(r.clone());
            r = parent_rel(&r).to_string();
        }
        if !removed.is_empty() {
            self.update_index(|_, files, dirs| {
                for r in &removed {
                    dirs.remove(&DirRef::new(area, r.as_str()));
                    files.retain(|f| !(f.area == area && f.parent() == r));
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Remove pastas vazias dentro de `share_path` (inclusive ela). Retorna se sobrou conteúdo.
    fn prune_tree(&self, share_path: &str) -> FsResult<bool> {
        let fs = self.fs.as_ref();
        let Some(entries) = ls(fs, share_path)? else { return Ok(true) };
        let mut has = false;
        let mut hidden = Vec::new();
        for e in entries {
            let child = join_share(share_path, &e.name);
            if e.is_dir {
                if self.prune_tree(&child)? {
                    has = true;
                }
            } else if is_hidden(&e.name) {
                hidden.push(child);
            } else {
                has = true;
            }
        }
        if !has {
            for h in hidden {
                let _ = fs.remove_file(&h);
            }
            return Ok(fs.remove_dir(share_path).is_err());
        }
        Ok(true)
    }

    /// Move; em caso de falha do servidor guarda o motivo e devolve `false`.
    fn try_move(&mut self, src: &str, dest: &str) -> FsResult<bool> {
        match self.fs.rename(src, dest) {
            Ok(()) => Ok(true),
            Err(e @ FsError::Connection(_)) => Err(e),
            Err(e) => {
                self.last_error = Some(e.reason());
                Ok(false)
            }
        }
    }

    /// Move todos os arquivos de `src` para `dest` mantendo a estrutura; pula os que já existem.
    fn merge_move_tree(&mut self, src: &str, dest: &str) -> FsResult<usize> {
        let mut moved = 0;
        let mut made = HashSet::new();
        let mut stack = vec![(src.to_string(), dest.to_string())];
        while let Some((s, d)) = stack.pop() {
            let Some(entries) = ls(self.fs.as_ref(), &s)? else { continue };
            for e in entries {
                let (sp, dp) = (join_share(&s, &e.name), join_share(&d, &e.name));
                if e.is_dir {
                    stack.push((sp, dp));
                    continue;
                }
                if self.fs.exists(&dp)? {
                    continue;
                }
                if made.insert(d.clone()) {
                    self.fs.mkdirs(&d)?;
                }
                if self.try_move(&sp, &dp)? {
                    moved += 1;
                }
            }
        }
        self.prune_tree(src)?;
        Ok(moved)
    }

    // ── Mostrar / ocultar ────────────────────────────────────────

    /// Move uma pasta (ou os vídeos soltos de um nível) entre `Videos/` e `.Arquivo/`.
    /// `activate` = tornar visível.
    pub fn move_item(&mut self, level_path: &str, item: &LevelItem, activate: bool) -> ItemResult {
        self.last_error = None;
        let r = self.move_item_inner(level_path, item, activate);
        match r {
            Ok(r) => r,
            Err(e) => Err(e.into()),
        }
    }

    fn move_item_inner(
        &mut self,
        level_path: &str,
        item: &LevelItem,
        activate: bool,
    ) -> FsResult<ItemResult> {
        let (src, dst) = if activate { (Area::Arquivo, Area::Videos) } else { (Area::Videos, Area::Arquivo) };

        if item.is_loose {
            let src_dir = smb_path(src, level_path);
            let Some(entries) = ls(self.fs.as_ref(), &src_dir)? else {
                return Ok(fail("Pasta não encontrada no HD"));
            };
            self.fs.mkdirs(&smb_path(dst, level_path))?;
            let mut moved = 0;
            for e in entries {
                if e.is_dir || is_hidden(&e.name) || !is_video(&e.name) {
                    continue;
                }
                let d = smb_path(dst, &join_rel(level_path, &e.name));
                if !self.fs.exists(&d)? && self.try_move(&join_share(&src_dir, &e.name), &d)? {
                    moved += 1;
                }
            }
            self.refresh_loose(level_path)?;
            self.update_index(|_, _, dirs| {
                add_dir_chain(dirs, dst, level_path);
                Ok(())
            })?;
            self.prune_up(src, level_path)?;
            return Ok(if moved > 0 {
                Ok(())
            } else {
                fail(self.last_error.clone().unwrap_or_else(|| "Nenhum arquivo movido".into()))
            });
        }

        let rel = join_rel(level_path, &item.name);
        let (s, d) = (smb_path(src, &rel), smb_path(dst, &rel));
        if !self.fs.exists(&s)? {
            return Ok(fail("Pasta não encontrada no HD (rode um novo scan)"));
        }
        let ok = if !self.fs.exists(&d)? {
            self.fs.mkdirs(parent_share(&d))?;
            self.try_move(&s, &d)?
        } else {
            let moved = self.merge_move_tree(&s, &d)?;
            moved > 0 || !self.fs.exists(&s)?
        };
        self.refresh_subtree(&rel)?;
        self.update_index(|_, _, dirs| {
            add_dir_chain(dirs, dst, level_path);
            Ok(())
        })?;
        self.prune_up(src, level_path)?;
        Ok(if ok {
            Ok(())
        } else {
            fail(self.last_error.clone().unwrap_or_else(|| "Nada foi movido".into()))
        })
    }

    // ── Nomes problemáticos ──────────────────────────────────────

    fn load_rename_map(&self) -> IndexMap<String, String> {
        let Ok(Some(txt)) = self.fs.read_text(RENAME_MAP_FILE) else { return IndexMap::new() };
        let Ok(serde_json::Value::Object(o)) = serde_json::from_str::<serde_json::Value>(&txt) else {
            return IndexMap::new();
        };
        o.into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect()
    }

    /// Mesmo formato do script (`json.dump(indent=2, ensure_ascii=False)`).
    fn save_rename_map(&mut self, map: IndexMap<String, String>) -> FsResult<()> {
        let json = serde_json::to_string_pretty(&map).expect("mapa serializável");
        self.fs.write_all(RENAME_MAP_FILE, json.as_bytes())?;
        self.rename_map = map;
        Ok(())
    }

    /// Pastas com caracteres problemáticos e o nome limpo, das mais fundas para as mais rasas.
    pub fn plan_fix(&self) -> FsResult<Vec<RenamePlan>> {
        let Some(idx) = &self.index else { return Ok(Vec::new()) };
        let mut cands: Vec<&DirRef> = idx
            .dirs
            .iter()
            .filter(|d| {
                let n = base_name(&d.rel);
                !is_hidden(n) && has_problem_chars(n)
            })
            .collect();
        cands.sort_by(|a, b| depth_of(&b.rel).cmp(&depth_of(&a.rel)).then_with(|| a.cmp(b)));
        let mut plan = Vec::new();
        for d in cands {
            let name = base_name(&d.rel);
            let new_name = clean_folder_name(name);
            if new_name == name {
                continue;
            }
            let new = smb_path(d.area, &join_rel(parent_rel(&d.rel), &new_name));
            if !self.fs.exists(&new)? {
                plan.push(RenamePlan { old_path: smb_path(d.area, &d.rel), new_path: new });
            }
        }
        Ok(plan)
    }

    /// Renomeia uma pasta e registra no mapa (salvo a cada item: se parar no meio, o mapa continua certo).
    pub fn fix_one(&mut self, p: &RenamePlan) -> ItemResult {
        self.last_error = None;
        if !self.try_move(&p.old_path, &p.new_path)? {
            return fail(self.last_error.clone().unwrap_or_default());
        }
        let mut map = self.load_rename_map();
        map.insert(pc_path_of(&p.new_path), pc_path_of(&p.old_path));
        self.save_rename_map(map)?;
        if let (Some((a, old_rel)), Some((_, new_rel))) = (area_rel_of(&p.old_path), area_rel_of(&p.new_path))
        {
            self.rename_prefix_in_index(a, &old_rel, &new_rel);
        }
        Ok(())
    }

    /// Renomeações registradas, das mais rasas para as mais fundas.
    pub fn plan_unfix(&mut self) -> FsResult<Vec<UnfixEntry>> {
        self.rename_map = self.load_rename_map();
        let mut v = Vec::new();
        for (new_pc, old_pc) in &self.rename_map {
            let n = share_path_of_pc(new_pc);
            let exists = self.fs.exists(&n)?;
            v.push(UnfixEntry { new_path: n, old_path: share_path_of_pc(old_pc), exists });
        }
        v.sort_by_key(|e| depth_of(&e.new_path));
        Ok(v)
    }

    /// Desfaz uma renomeação. Chame na ordem de [`plan_unfix`](Self::plan_unfix) (mais rasas
    /// primeiro): a existência é checada na hora, porque restaurar a pasta-pai muda o caminho das filhas.
    pub fn unfix_one(&mut self, e: &UnfixEntry) -> ItemResult {
        self.last_error = None;
        if !self.fs.exists(&e.new_path)? {
            return fail("Pasta não existe mais");
        }
        if self.fs.exists(&e.old_path)? {
            return fail("Já existe uma pasta com o nome original");
        }
        if !self.try_move(&e.new_path, &e.old_path)? {
            return fail(self.last_error.clone().unwrap_or_default());
        }
        let mut map = self.load_rename_map();
        map.shift_remove(&pc_path_of(&e.new_path));
        self.save_rename_map(map)?;
        if let (Some((a, nr)), Some((_, or))) = (area_rel_of(&e.new_path), area_rel_of(&e.old_path)) {
            self.rename_prefix_in_index(a, &nr, &or);
        }
        Ok(())
    }

    pub fn clear_rename_map(&mut self) -> ItemResult {
        Ok(self.save_rename_map(IndexMap::new())?)
    }

    // ── Reset ────────────────────────────────────────────────────

    /// Itens de `.Arquivo/` que o reset move de volta para `Videos/`: cada pasta e, juntos,
    /// os vídeos soltos. Depois do reset, rode um [`full_scan`](Self::full_scan).
    pub fn reset_entries(&self) -> FsResult<Vec<String>> {
        let entries = ls(self.fs.as_ref(), Area::Arquivo.root())?.unwrap_or_default();
        let mut dirs: Vec<String> =
            entries.iter().filter(|e| e.is_dir && !is_hidden(&e.name)).map(|e| e.name.clone()).collect();
        dirs.sort_by_cached_key(|n| n.to_lowercase());
        if entries.iter().any(|e| !e.is_dir && is_video(&e.name)) {
            dirs.push(LOOSE_NAME.to_string());
        }
        Ok(dirs)
    }

    /// Move um item de [`reset_entries`](Self::reset_entries) para `Videos/`, mesclando se já existir.
    pub fn reset_one(&mut self, name: &str) -> ItemResult {
        self.last_error = None;
        if name == LOOSE_NAME {
            let mut ok = true;
            for e in ls(self.fs.as_ref(), Area::Arquivo.root())?.unwrap_or_default() {
                if e.is_dir || !is_video(&e.name) {
                    continue;
                }
                let dest = smb_path(Area::Videos, &e.name);
                if !self.fs.exists(&dest)? && !self.try_move(&smb_path(Area::Arquivo, &e.name), &dest)? {
                    ok = false;
                }
            }
            return if ok { Ok(()) } else { fail(self.last_error.clone().unwrap_or_default()) };
        }
        let (src, dest) = (smb_path(Area::Arquivo, name), smb_path(Area::Videos, name));
        if !self.fs.exists(&dest)? {
            return if self.try_move(&src, &dest)? {
                Ok(())
            } else {
                fail(self.last_error.clone().unwrap_or_default())
            };
        }
        if self.merge_move_tree(&src, &dest)? > 0 || !self.fs.exists(&src)? {
            Ok(())
        } else {
            fail(self.last_error.clone().unwrap_or_else(|| "Nada foi mesclado".into()))
        }
    }
}
