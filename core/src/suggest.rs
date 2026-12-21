//! Sugere a pasta de destino no HD de um download pelo nome, comparando com o que já está
//! no índice.
//!
//! 1. Primeiro com os **vídeos** do HD: `[Grupo] Série - Episódio 11 [1080p].mkv` vai para a
//!    pasta onde estão os outros episódios com o mesmo título (a da mesma temporada ou a de
//!    numeração mais próxima), seja qual for o nome dessa pasta.
//! 2. Se nenhum vídeo tem o mesmo título, com o nome das **pastas**: `One.Piece.1120.mkv` vai
//!    para dentro de `One Piece/`, e uma pasta `Frieren S02 [1080p]` para dentro de `Frieren/`.
//!
//! Heurística conservadora: o título (sem grupo, qualidade, ano, número do episódio e acentos)
//! tem que ser igual. Sem sugestão, o app usa o destino escolhido pelo usuário.

use crate::model::{Area, MediaIndex, base_name, depth_of, is_hidden, parent_rel};
use std::collections::HashMap;

/// O que dá para tirar de um nome de arquivo ou pasta.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Parsed {
    /// Palavras do título, minúsculas e sem acento (`"one piece"`).
    pub title: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// Ano depois do título (`Berserk - 2016 - 01`): separa versões da mesma série.
    pub year: Option<u32>,
    /// Grupo do lançamento, a primeira palavra do `[...]` do início (`[Kyoshiro Fansub]` = `kyoshiro`).
    pub group: Option<String>,
    /// Filme, OVA ou especial (não é episódio da série).
    pub extra: bool,
    /// Todas as palavras do nome, inclusive as entre colchetes, sem números (para comparar
    /// lançamentos: `blu ray dual audio 1080p` contra `web dl 1080p`).
    pub words: Vec<String>,
}

/// Palavras que marcam o fim do título (qualidade, codec, idioma, fonte).
const STOP_WORDS: &[&str] = &[
    "480p",
    "576p",
    "720p",
    "1080p",
    "1080i",
    "2160p",
    "4k",
    "uhd",
    "hdr",
    "hdr10",
    "dv",
    "x264",
    "x265",
    "h264",
    "h265",
    "hevc",
    "avc",
    "av1",
    "xvid",
    "10bit",
    "8bit",
    "web",
    "webrip",
    "webdl",
    "web-dl",
    "hdtv",
    "bluray",
    "bdrip",
    "brrip",
    "dvdrip",
    "remux",
    "aac",
    "ac3",
    "eac3",
    "dts",
    "ddp5",
    "dd5",
    "dual",
    "dublado",
    "legendado",
    "multi",
    "complete",
    "completa",
    "proper",
    "repack",
    "extended",
];

fn fold(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }
}

/// Tira o conteúdo entre colchetes, chaves e parênteses (`[SubsPlease]`, `(2019)`).
fn strip_groups(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// Número de até 4 dígitos, aceitando sufixo de versão (`039v3` = 39).
fn num(s: &str) -> Option<u32> {
    let s = match s.split_once('v') {
        Some((n, v)) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => n,
        _ => s,
    };
    if s.is_empty() || s.len() > 4 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn is_year(t: &str) -> bool {
    t.len() == 4 && num(t).is_some_and(|y| (1900..=2099).contains(&y))
}

/// `s01e02`, `s01`, `e02`, `1x02`.
fn season_episode(t: &str) -> Option<(Option<u32>, Option<u32>)> {
    if let Some(rest) = t.strip_prefix('s') {
        if let Some((s, e)) = rest.split_once('e') {
            return Some((Some(num(s)?), Some(num(e)?)));
        }
        return num(rest).map(|s| (Some(s), None));
    }
    if let Some(rest) = t.strip_prefix("ep").or_else(|| t.strip_prefix('e')) {
        return num(rest).map(|e| (None, Some(e)));
    }
    if let Some((s, e)) = t.split_once('x') {
        return Some((Some(num(s)?), Some(num(e)?)));
    }
    None
}

/// Lê título, temporada e episódio de um nome (com ou sem extensão).
pub fn parse_name(name: &str, is_file: bool) -> Parsed {
    let stem = if is_file { name.rsplit_once('.').map_or(name, |(s, _)| s) } else { name };
    let group = stem.trim_start().strip_prefix('[').and_then(|g| {
        let g = g.split(']').next()?.to_lowercase();
        let w: String = g
            .chars()
            .map(fold)
            .skip_while(|c| !c.is_alphanumeric())
            .take_while(|c| c.is_alphanumeric())
            .collect();
        (!w.is_empty()).then_some(w)
    });
    let clean: String = strip_groups(stem)
        .to_lowercase()
        .chars()
        .map(fold)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let tokens: Vec<&str> = clean.split_whitespace().collect();
    let mut words: Vec<String> = stem
        .to_lowercase()
        .chars()
        .map(fold)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .filter(|w| num(w).is_none() && season_episode(w).is_none())
        .map(str::to_string)
        .collect();
    words.sort();
    words.dedup();
    let mut p = Parsed { group, words, ..Parsed::default() };
    let mut title: Vec<&str> = Vec::new();
    let mut done = false;
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i];
        let next = tokens.get(i + 1).and_then(|n| num(n));
        if let Some((s, e)) = season_episode(t) {
            p.season = p.season.or(s);
            p.episode = p.episode.or(e);
            done = true;
        } else if matches!(t, "temporada" | "season" | "temp") {
            if next.is_some() {
                p.season = p.season.or(next);
                i += 1;
            }
            done = true;
        } else if matches!(t, "episodio" | "episode" | "ep" | "cap" | "capitulo") {
            if next.is_some() {
                p.episode = p.episode.or(next);
                i += 1;
            }
            done = true;
        } else if matches!(t, "filme" | "movie" | "ova" | "oav" | "especial" | "special" | "arco" | "arc")
            && !title.is_empty()
        {
            p.extra |= !matches!(t, "arco" | "arc");
            // `Série - Filme 01 - Nome`, `Série - Arco 2`: o título é o que vem antes; não é episódio.
            if next.is_some() {
                i += 1;
            }
            done = true;
        } else if is_year(t) && !title.is_empty() {
            p.year = p.year.or(num(t));
            done = true;
        } else if let Some(n) = num(t) {
            if !title.is_empty() {
                match next {
                    // `Série 2 - 14`: temporada e episódio.
                    Some(m) if n <= 30 && p.season.is_none() && p.episode.is_none() => {
                        p.season = Some(n);
                        p.episode = Some(m);
                        i += 1;
                    }
                    // Número solto depois do título: episódio (numeração absoluta, comum em animes).
                    _ => p.episode = p.episode.or(Some(n)),
                }
                done = true;
            }
        } else if STOP_WORDS.contains(&t) {
            done = true;
        } else if !done {
            title.push(t);
        }
        i += 1;
    }
    p.title = title.join(" ");
    p
}

/// Destino sugerido para um download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub area: Area,
    /// Pasta de destino, relativa à área (`One Piece/11 Egghead`).
    pub dest: String,
    /// Por que essa pasta (mostrado na fila).
    pub reason: String,
}

/// Um vídeo do índice já lido.
struct Video {
    dir: String,
    area: Area,
    season: Option<u32>,
    episode: Option<u32>,
    year: Option<u32>,
    group: Option<String>,
    extra: bool,
    mtime: i64,
    words: Vec<String>,
    /// A temporada veio do nome da pasta (`Temporada 02/`), não do nome do arquivo.
    season_from_dir: bool,
}

/// Uma pasta do HD e o título lido do nome dela.
struct Folder {
    rel: String,
    area: Area,
    title: String,
}

/// Índice de títulos montado uma vez a partir do [`MediaIndex`] (milhares de nomes): monte de
/// novo só quando a biblioteca mudar.
pub struct Matcher {
    videos: Vec<Video>,
    /// Título → vídeos com esse título (fora da raiz das áreas).
    by_title: HashMap<String, Vec<usize>>,
    /// Mais rasas primeiro.
    folders: Vec<Folder>,
}

/// Títulos muito curtos ("ep", "a") dão falso positivo.
fn usable(title: &str) -> bool {
    title.chars().filter(|c| c.is_alphanumeric()).count() >= 3
}

/// Pasta → resumo dos vídeos candidatos que estão nela.
#[derive(Default)]
struct Group {
    count: usize,
    seasons: HashMap<u32, usize>,
    min_ep: Option<u32>,
    max_ep: Option<u32>,
    in_videos: usize,
    season_from_dir: bool,
    /// Vídeo mais recente da pasta: no empate, um episódio novo continua o que foi baixado por último.
    newest: i64,
    /// Semelhança (0–1000) do nome mais parecido da pasta com o do download.
    sim: u32,
}

/// Semelhança entre dois conjuntos ordenados de palavras (Jaccard × 1000).
fn similarity(a: &[String], b: &[String]) -> u32 {
    let (mut i, mut j, mut both) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => (both, i, j) = (both + 1, i + 1, j + 1),
        }
    }
    let all = a.len() + b.len() - both;
    (both * 1000).checked_div(all).unwrap_or(0) as u32
}

impl Group {
    fn season(&self) -> Option<u32> {
        self.seasons.iter().max_by_key(|(s, n)| (**n, std::cmp::Reverse(**s))).map(|(s, _)| *s)
    }
    fn area(&self) -> Area {
        if self.in_videos * 2 >= self.count { Area::Videos } else { Area::Arquivo }
    }
    fn range(&self) -> String {
        format!("{}–{}", self.min_ep.unwrap_or(0), self.max_ep.unwrap_or(0))
    }
}

/// A pasta com mais vídeos (no empate, a de menor nome).
fn biggest<'a>(it: impl Iterator<Item = (&'a &'a str, &'a Group)>) -> Option<(String, &'a Group)> {
    it.max_by(|a, b| {
        (a.1.sim / 100)
            .cmp(&(b.1.sim / 100))
            .then(a.1.count.cmp(&b.1.count))
            .then(a.1.newest.cmp(&b.1.newest))
            .then_with(|| b.0.cmp(a.0))
    })
    .map(|(d, g)| (d.to_string(), g))
}

/// Pasta comum mais funda de várias pastas.
fn common_ancestor<'a>(dirs: impl IntoIterator<Item = &'a str>) -> String {
    let mut it = dirs.into_iter();
    let Some(first) = it.next() else { return String::new() };
    let mut parts: Vec<&str> = first.split('/').collect();
    for d in it {
        let n = parts.iter().zip(d.split('/')).take_while(|(a, b)| *a == b).count();
        parts.truncate(n);
    }
    parts.join("/")
}

impl Matcher {
    pub fn new(idx: &MediaIndex) -> Self {
        let mut videos = Vec::new();
        let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
        for f in idx.files.iter().filter(|f| !f.rel.split('/').any(is_hidden)) {
            let dir = parent_rel(&f.rel);
            let p = parse_name(f.name(), true);
            let dir_season = if p.season.is_none() && !dir.is_empty() {
                parse_name(base_name(dir), false).season
            } else {
                None
            };
            if !dir.is_empty() && usable(&p.title) {
                by_title.entry(p.title).or_default().push(videos.len());
            }
            videos.push(Video {
                dir: dir.to_string(),
                area: f.area,
                season: p.season.or(dir_season),
                episode: p.episode,
                year: p.year.or_else(|| parse_name(base_name(dir), false).year),
                group: p.group.clone(),
                extra: p.extra,
                mtime: f.mtime,
                words: p.words,
                season_from_dir: dir_season.is_some(),
            });
        }
        let mut seen = std::collections::HashSet::new();
        let mut folders: Vec<Folder> = idx
            .dirs
            .iter()
            .filter(|d| !d.rel.split('/').any(is_hidden) && seen.insert(d.rel.as_str()))
            .map(|d| Folder {
                rel: d.rel.clone(),
                area: d.area,
                title: parse_name(base_name(&d.rel), false).title,
            })
            .collect();
        folders.sort_by(|a, b| (depth_of(&a.rel), &a.rel).cmp(&(depth_of(&b.rel), &b.rel)));
        Matcher { videos, by_title, folders }
    }

    fn groups(&self, cands: impl Iterator<Item = usize>, p: &Parsed) -> HashMap<&str, Group> {
        let mut groups: HashMap<&str, Group> = HashMap::new();
        for v in cands.map(|i| &self.videos[i]) {
            let g = groups.entry(v.dir.as_str()).or_default();
            g.count += 1;
            g.in_videos += usize::from(v.area == Area::Videos);
            g.season_from_dir |= v.season_from_dir;
            g.newest = g.newest.max(v.mtime);
            g.sim = g.sim.max(similarity(&p.words, &v.words));
            if let Some(s) = v.season {
                *g.seasons.entry(s).or_default() += 1;
            }
            if let Some(e) = v.episode {
                g.min_ep = Some(g.min_ep.map_or(e, |m| m.min(e)));
                g.max_ep = Some(g.max_ep.map_or(e, |m| m.max(e)));
            }
        }
        groups
    }

    /// Entre as pastas dos vídeos candidatos, a melhor para um episódio novo.
    fn pick(&self, groups: &HashMap<&str, Group>, p: &Parsed) -> Option<(Area, String, String)> {
        if groups.is_empty() {
            return None;
        }
        if let Some(s) = p.season {
            if let Some((dir, g)) = biggest(groups.iter().filter(|(_, g)| g.season() == Some(s))) {
                return Some((g.area(), dir, format!("mesma temporada ({s})")));
            }
            // Temporada nova: na pasta acima das temporadas que já existem.
            let up: Vec<&str> =
                groups.iter().map(|(d, g)| if g.season_from_dir { parent_rel(d) } else { *d }).collect();
            let dest = common_ancestor(up.iter().copied());
            let in_videos: usize = groups.values().map(|g| g.in_videos).sum();
            let total: usize = groups.values().map(|g| g.count).sum();
            let area = if in_videos * 2 >= total { Area::Videos } else { Area::Arquivo };
            return Some((area, dest, format!("temporada {s} ainda não está no HD")));
        }
        if let Some(e) = p.episode {
            let dist = |g: &Group| match (g.min_ep, g.max_ep) {
                (Some(lo), Some(hi)) if (lo..=hi).contains(&e) => 0,
                (Some(lo), Some(hi)) => lo.abs_diff(e).min(hi.abs_diff(e)),
                _ => u32::MAX,
            };
            if let Some((dir, g)) = groups.iter().filter(|(_, g)| dist(g) != u32::MAX).min_by(|a, b| {
                // Episódio dentro da numeração (ou logo depois); depois o nome mais parecido; depois o mais recente.
                let near = |g: &Group| if dist(g) <= 1 { 0 } else { dist(g) };
                near(a.1)
                    .cmp(&near(b.1))
                    .then(b.1.sim.cmp(&a.1.sim))
                    .then(dist(a.1).cmp(&dist(b.1)))
                    .then(b.1.newest.cmp(&a.1.newest))
                    .then(a.0.cmp(b.0))
            }) {
                let why = if dist(g) == 0 {
                    format!("episódios {} estão aí", g.range())
                } else {
                    format!("episódios mais próximos ({})", g.range())
                };
                return Some((g.area(), dir.to_string(), why));
            }
        }
        let (dir, g) = biggest(groups.iter())?;
        Some((g.area(), dir, format!("{} vídeo(s) com esse nome", g.count)))
    }

    /// Fica com os vídeos mais parecidos com `p`: mesmo ano (se o nome tiver), mesmo tipo
    /// (episódio ou filme/OVA) e mesmo grupo. Cada filtro só vale se sobrar algum vídeo.
    fn narrow(&self, mut ids: Vec<usize>, p: &Parsed) -> Vec<usize> {
        let filters: [&dyn Fn(&Video) -> bool; 3] =
            [&|v| p.year.is_none() || v.year == p.year, &|v| v.extra == p.extra, &|v| {
                p.group.is_none() || v.group == p.group
            }];
        for keep in filters {
            let kept: Vec<usize> = ids.iter().copied().filter(|&i| keep(&self.videos[i])).collect();
            if !kept.is_empty() {
                ids = kept;
            }
        }
        ids
    }

    /// Pasta cujo título é igual (a mais rasa, se houver várias).
    fn folder(&self, title: &str) -> Option<&Folder> {
        if !usable(title) {
            return None;
        }
        self.folders.iter().find(|f| f.title == title)
    }

    /// Vídeos dentro de uma pasta (em qualquer nível).
    fn inside<'a>(&'a self, rel: &'a str) -> impl Iterator<Item = usize> + 'a {
        let pre = format!("{rel}/");
        self.videos
            .iter()
            .enumerate()
            .filter(move |(_, v)| v.dir == rel || v.dir.starts_with(&pre))
            .map(|(i, _)| i)
    }

    /// Sugere onde pôr `name` (arquivo ou pasta do PC). `None` se nada no HD se parece com ele.
    pub fn suggest(&self, name: &str, is_dir: bool) -> Option<Suggestion> {
        let p = parse_name(name, !is_dir);
        if !usable(&p.title) {
            return None;
        }
        let same_videos = self.by_title.get(&p.title);
        let mk = |area, dest: String, reason: String| Some(Suggestion { area, dest, reason });

        if !is_dir {
            // 1. Vídeos com o mesmo título.
            if let Some(ids) = same_videos {
                let groups = self.groups(self.narrow(ids.clone(), &p).into_iter(), &p);
                if let Some((area, dest, why)) = self.pick(&groups, &p) {
                    return mk(area, dest, format!("mesmo nome dos vídeos do HD: {why}"));
                }
            }
            // 2. Pasta com o mesmo título.
            let f = self.folder(&p.title)?;
            let name = base_name(&f.rel);
            let groups = self.groups(self.narrow(self.inside(&f.rel).collect(), &p).into_iter(), &p);
            return match self.pick(&groups, &p) {
                Some((area, dest, why)) => mk(area, dest, format!("parecido com \"{name}\": {why}")),
                None => mk(f.area, f.rel.clone(), format!("pasta \"{name}\"")),
            };
        }

        // Pasta do PC: primeiro pelo nome das pastas do HD.
        if let Some(f) = self.folder(&p.title) {
            let name = base_name(&f.rel);
            let groups = self.groups(self.inside(&f.rel), &p);
            let area = if groups.is_empty() {
                f.area
            } else {
                let (v, t) = groups.values().fold((0, 0), |(v, t), g| (v + g.in_videos, t + g.count));
                if v * 2 >= t { Area::Videos } else { Area::Arquivo }
            };
            return if p.season.is_none() && p.episode.is_none() {
                // A mesma série (ex.: "Breaking Bad [1080p]"): junta com a pasta que já existe.
                mk(area, parent_rel(&f.rel).to_string(), format!("junta com \"{name}\""))
            } else {
                // Uma temporada ou parte da série: vai para dentro dela.
                mk(area, f.rel.clone(), format!("parte de \"{name}\""))
            };
        }
        // Depois pelos vídeos: a pasta nova fica ao lado da que tem mais vídeos com esse nome
        // (ex.: o próximo arco), ou dentro dela se ela for a própria pasta da série.
        let groups = self.groups(self.narrow(same_videos?.clone(), &p).into_iter(), &p);
        let (dir, g) = biggest(groups.iter())?;
        let base = base_name(&dir);
        if depth_of(&dir) <= 1 {
            mk(g.area(), dir.clone(), format!("dentro de \"{base}\", que tem vídeos com esse nome"))
        } else {
            mk(
                g.area(),
                parent_rel(&dir).to_string(),
                format!("ao lado de \"{base}\", que tem vídeos com esse nome"),
            )
        }
    }
}

/// Atalho: monta o [`Matcher`] e sugere (para uma sugestão só; para várias, reuse o `Matcher`).
pub fn suggest(idx: &MediaIndex, name: &str, is_dir: bool) -> Option<Suggestion> {
    Matcher::new(idx).suggest(name, is_dir)
}
