//! Modelo e regras compartilhadas com o app Android (`Model.kt`) e o script de PC.
//!
//! Dois formatos de caminho:
//! - **rel**: relativo à raiz de uma [`Area`], separado por `/` (ex.: `Serie/S01`);
//! - **share path**: relativo à raiz do compartilhamento, separado por `\` (ex.: `.Arquivo\Serie\S01`).

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Pastas na raiz do compartilhamento, as mesmas do `deco-manager.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Area {
    /// `Videos/`: visível pro DLNA.
    Videos,
    /// `.Arquivo/`: oculto (o Deco ignora pastas que começam com ponto).
    Arquivo,
}

impl Area {
    pub const ALL: [Area; 2] = [Area::Videos, Area::Arquivo];

    pub fn root(self) -> &'static str {
        match self {
            Area::Videos => "Videos",
            Area::Arquivo => ".Arquivo",
        }
    }

    pub fn from_root(root: &str) -> Option<Area> {
        Area::ALL.into_iter().find(|a| a.root() == root)
    }

    /// A outra área (destino de um mover).
    pub fn other(self) -> Area {
        match self {
            Area::Videos => Area::Arquivo,
            Area::Arquivo => Area::Videos,
        }
    }
}

pub const VIDEO_EXTS: [&str; 11] =
    ["mkv", "avi", "mp4", "ts", "wmv", "flv", "mov", "m4v", "mpg", "mpeg", "vob"];

/// Caracteres que podem travar o indexador DLNA em nomes de pasta.
pub static PROBLEM_CHARS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[()\[\]{}!@#$%^&+=]").unwrap());
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

/// Ponto de montagem do script no PC: o mapa de renomeações guarda caminhos nesse formato.
pub const PC_MOUNT: &str = "/mnt/deco";
pub const RENAME_MAP_FILE: &str = ".deco-manager-renames.json";
/// Nome da linha que junta os vídeos soltos de um nível.
pub const LOOSE_NAME: &str = "(arquivos soltos)";
pub const DEFAULT_MAX_VIDEOS: usize = 5600;

// ── Helpers de caminho ─────────────────────────────────────────

pub fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) => name[i + 1..].to_lowercase(),
        None => String::new(),
    }
}

pub fn is_video(name: &str) -> bool {
    VIDEO_EXTS.contains(&ext_of(name).as_str())
}

pub fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// Vídeo que o DLNA do Deco enxerga e que entra no índice: extensão de vídeo e nenhum
/// trecho do caminho oculto (o Deco ignora `.x.mkv`, `._x.mkv` do macOS e pastas `.x/`).
pub fn is_indexed_video(rel: &str) -> bool {
    is_video(base_name(rel)) && !rel.split('/').any(is_hidden)
}

pub fn join_rel(a: &str, b: &str) -> String {
    if a.is_empty() { b.to_string() } else { format!("{a}/{b}") }
}

pub fn parent_rel(r: &str) -> &str {
    r.rfind('/').map_or("", |i| &r[..i])
}

/// Último segmento, aceitando `/` ou `\`.
pub fn base_name(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

pub fn depth_of(p: &str) -> usize {
    if p.is_empty() { 0 } else { p.chars().filter(|&c| c == '/' || c == '\\').count() + 1 }
}

pub fn smb_path(area: Area, rel: &str) -> String {
    if rel.is_empty() {
        area.root().to_string()
    } else {
        format!("{}\\{}", area.root(), rel.replace('/', "\\"))
    }
}

pub fn join_share(a: &str, b: &str) -> String {
    if a.is_empty() { b.to_string() } else { format!("{a}\\{b}") }
}

pub fn parent_share(p: &str) -> &str {
    p.rfind('\\').map_or("", |i| &p[..i])
}

pub fn pc_path_of(share_path: &str) -> String {
    format!("{PC_MOUNT}/{}", share_path.replace('\\', "/"))
}

pub fn share_path_of_pc(pc: &str) -> String {
    pc.strip_prefix(&format!("{PC_MOUNT}/")).unwrap_or(pc).replace('/', "\\")
}

/// Converte um share path em (Area, rel), se estiver dentro de uma das áreas.
pub fn area_rel_of(share_path: &str) -> Option<(Area, String)> {
    let norm = share_path.replace('\\', "/");
    let (root, rel) = norm.split_once('/').unwrap_or((&norm, ""));
    Some((Area::from_root(root)?, rel.to_string()))
}

/// Tira os caracteres problemáticos, junta espaços e apara pontos/espaços nas pontas.
/// Se sobrar nada, mantém o nome original (igual ao script).
pub fn clean_folder_name(name: &str) -> String {
    let cleaned = PROBLEM_CHARS.replace_all(name, "");
    let cleaned = SPACES.replace_all(&cleaned, " ");
    let cleaned = cleaned.trim().trim_matches(|c| c == '.' || c == ' ');
    if cleaned.is_empty() { name.to_string() } else { cleaned.to_string() }
}

pub fn has_problem_chars(name: &str) -> bool {
    PROBLEM_CHARS.is_match(name)
}

// ── Índice em memória ──────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VideoFile {
    pub area: Area,
    pub rel: String,
    pub size: u64,
    /// Última modificação, em milissegundos desde 1970.
    pub mtime: i64,
}

impl VideoFile {
    pub fn parent(&self) -> &str {
        parent_rel(&self.rel)
    }
    pub fn name(&self) -> &str {
        base_name(&self.rel)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DirRef {
    pub area: Area,
    pub rel: String,
}

impl DirRef {
    pub fn new(area: Area, rel: impl Into<String>) -> Self {
        DirRef { area, rel: rel.into() }
    }
}

/// Uma linha de um nível: uma pasta (somando as duas áreas) ou os arquivos soltos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelItem {
    pub name: String,
    pub active: usize,
    pub inactive: usize,
    pub is_loose: bool,
}

impl LevelItem {
    pub fn total(&self) -> usize {
        self.active + self.inactive
    }
    pub fn fully_active(&self) -> bool {
        self.inactive == 0 && self.active > 0
    }
    pub fn partial(&self) -> bool {
        self.active > 0 && self.inactive > 0
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaIndex {
    pub files: Vec<VideoFile>,
    pub dirs: HashSet<DirRef>,
    /// Quando o scan completo foi feito (ms desde 1970).
    pub scanned_at: i64,
}

impl MediaIndex {
    pub fn count(&self, area: Area) -> usize {
        self.files.iter().filter(|f| f.area == area).count()
    }

    /// Quantidade e soma dos tamanhos dos vídeos de uma área.
    pub fn stats(&self, area: Area) -> (usize, u64) {
        self.files.iter().filter(|f| f.area == area).fold((0, 0), |(n, s), f| (n + 1, s + f.size))
    }

    /// Conteúdo de um nível, juntando Videos/ e .Arquivo/ (igual ao `scan_dir_level` do script).
    /// Só aparecem pastas com vídeos; nomes ocultos (".x") ficam de fora.
    pub fn level(&self, path: &str) -> Vec<LevelItem> {
        let prefix = if path.is_empty() { String::new() } else { format!("{path}/") };
        let mut dirs: HashMap<&str, [usize; 2]> = HashMap::new();
        let mut loose = [0usize; 2];
        for f in &self.files {
            let Some(rest) = f.rel.strip_prefix(&prefix) else { continue };
            let slot = if f.area == Area::Videos { 0 } else { 1 };
            match rest.find('/') {
                None => {
                    if !is_hidden(rest) {
                        loose[slot] += 1;
                    }
                }
                Some(i) => {
                    let name = &rest[..i];
                    if !is_hidden(name) {
                        dirs.entry(name).or_default()[slot] += 1;
                    }
                }
            }
        }
        let mut items: Vec<LevelItem> = dirs
            .into_iter()
            .map(|(n, c)| LevelItem { name: n.to_string(), active: c[0], inactive: c[1], is_loose: false })
            .collect();
        items.sort_by_cached_key(|i| i.name.to_lowercase());
        if loose[0] + loose[1] > 0 {
            items.push(LevelItem {
                name: LOOSE_NAME.to_string(),
                active: loose[0],
                inactive: loose[1],
                is_loose: true,
            });
        }
        items
    }

    /// Vídeos soltos de um nível (as duas áreas), na mesma regra do [`level`](Self::level).
    pub fn loose_files(&self, path: &str) -> Vec<&VideoFile> {
        let mut v: Vec<&VideoFile> =
            self.files.iter().filter(|f| f.parent() == path && !is_hidden(f.name())).collect();
        v.sort_by_cached_key(|f| f.name().to_lowercase());
        v
    }

    /// Formato compacto do cache local (o mesmo do app Android).
    pub fn to_json(&self) -> String {
        let files: Vec<_> = self
            .files
            .iter()
            .map(|f| serde_json::json!([area_ord(f.area), f.rel, f.size, f.mtime]))
            .collect();
        let mut dirs: Vec<&DirRef> = self.dirs.iter().collect();
        dirs.sort();
        let dirs: Vec<_> = dirs.iter().map(|d| serde_json::json!([area_ord(d.area), d.rel])).collect();
        serde_json::json!({ "scannedAt": self.scanned_at, "files": files, "dirs": dirs }).to_string()
    }

    pub fn from_json(s: &str) -> Option<MediaIndex> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(rename = "scannedAt")]
            scanned_at: i64,
            files: Vec<(u8, String, u64, i64)>,
            dirs: Vec<(u8, String)>,
        }
        let raw: Raw = serde_json::from_str(s).ok()?;
        let mut files = Vec::with_capacity(raw.files.len());
        for (a, rel, size, mtime) in raw.files {
            files.push(VideoFile { area: area_of_ord(a)?, rel, size, mtime });
        }
        let mut dirs = HashSet::with_capacity(raw.dirs.len());
        for (a, rel) in raw.dirs {
            dirs.insert(DirRef { area: area_of_ord(a)?, rel });
        }
        Some(MediaIndex { files, dirs, scanned_at: raw.scanned_at })
    }
}

fn area_ord(a: Area) -> u8 {
    match a {
        Area::Videos => 0,
        Area::Arquivo => 1,
    }
}

fn area_of_ord(o: u8) -> Option<Area> {
    match o {
        0 => Some(Area::Videos),
        1 => Some(Area::Arquivo),
        _ => None,
    }
}

// ── Formatação (pt-BR) ─────────────────────────────────────────

/// Tamanho em GB (ou MB, se pequeno), com vírgula decimal: `1,5 GB`, `700 MB`.
pub fn human_size(bytes: u64) -> String {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        format!("{gb:.1} GB").replace('.', ",")
    } else {
        format!("{:.0} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Número com separador de milhar brasileiro: `5.600`.
pub fn fmt_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}
