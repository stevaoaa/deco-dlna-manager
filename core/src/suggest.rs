//! Sugere a pasta de destino no HD de um download pelo nome, comparando com o que já está
//! no índice: `One.Piece.1120.1080p.mkv` vai para a pasta de One Piece onde estão os
//! episódios mais próximos, `Frieren.S02E03.mkv` para a temporada 2 de Frieren, e uma pasta
//! `Frieren S02 [1080p]` para dentro de `Frieren/`.
//!
//! Heurística conservadora: só sugere quando o título bate por palavras inteiras com o nome
//! de uma pasta que já existe. Sem sugestão, o app usa o destino escolhido pelo usuário.

use crate::model::{Area, MediaIndex, base_name, depth_of, is_hidden, parent_rel};
use std::collections::HashMap;

/// O que dá para tirar de um nome de arquivo ou pasta.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Parsed {
    /// Palavras do título, minúsculas e sem acento (`"one piece"`).
    pub title: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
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

fn num(s: &str) -> Option<u32> {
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
    if let Some(rest) = t.strip_prefix('e').or_else(|| t.strip_prefix("ep")) {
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
    let clean: String = strip_groups(stem)
        .to_lowercase()
        .chars()
        .map(fold)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let tokens: Vec<&str> = clean.split_whitespace().collect();
    let mut p = Parsed::default();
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
        } else if matches!(t, "temporada" | "season" | "temp") && next.is_some() {
            p.season = p.season.or(next);
            i += 1;
            done = true;
        } else if matches!(t, "episodio" | "episode" | "ep" | "cap" | "capitulo") && next.is_some() {
            p.episode = p.episode.or(next);
            i += 1;
            done = true;
        } else if is_year(t) && !title.is_empty() {
            done = true;
        } else if let Some(n) = num(t) {
            // Número solto depois do título: episódio (numeração absoluta, comum em animes).
            if !title.is_empty() {
                p.episode = p.episode.or(Some(n));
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

/// Uma pasta do HD (as duas áreas juntas) e o título lido do nome dela.
struct Folder<'a> {
    rel: &'a str,
    title: String,
}

fn folders(idx: &MediaIndex) -> Vec<Folder<'_>> {
    let mut seen = std::collections::HashSet::new();
    let mut v: Vec<Folder> = idx
        .dirs
        .iter()
        .filter(|d| seen.insert(d.rel.as_str()) && !d.rel.split('/').any(is_hidden))
        .map(|d| Folder { rel: d.rel.as_str(), title: parse_name(base_name(&d.rel), false).title })
        .collect();
    v.sort_by(|a, b| (depth_of(a.rel), a.rel).cmp(&(depth_of(b.rel), b.rel)));
    v
}

/// A pasta cujo título é igual ao do download (a mais rasa, se houver várias).
fn find_series<'a>(folders: &'a [Folder<'a>], title: &str) -> Option<&'a Folder<'a>> {
    // Títulos muito curtos ("ep", "a") dão falso positivo.
    if title.chars().filter(|c| c.is_alphanumeric()).count() < 3 {
        return None;
    }
    folders.iter().find(|f| f.title == title)
}

/// Área onde estão a maioria dos vídeos dentro de `rel` (Videos/ no empate ou sem vídeos).
fn majority_area(idx: &MediaIndex, rel: &str) -> Area {
    let pre = format!("{rel}/");
    let (mut v, mut a) = (0, 0);
    for f in idx.files.iter().filter(|f| rel.is_empty() || f.rel.starts_with(&pre)) {
        if f.area == Area::Videos { v += 1 } else { a += 1 }
    }
    if a > v { Area::Arquivo } else { Area::Videos }
}

/// Temporada de um vídeo dentro da série: do nome dele ou de alguma pasta no caminho.
fn season_of(series: &str, rel: &str) -> Option<u32> {
    let inner = rel.strip_prefix(series).unwrap_or(rel).trim_start_matches('/');
    let mut segs: Vec<&str> = inner.split('/').collect();
    let file = segs.pop().unwrap_or_default();
    parse_name(file, true).season.or_else(|| segs.iter().rev().find_map(|s| parse_name(s, false).season))
}

/// Escolhe, dentro da série, a pasta onde um episódio novo deve cair.
fn pick_episode_folder(idx: &MediaIndex, series: &str, p: &Parsed) -> (String, String) {
    let pre = format!("{series}/");
    // Pasta → (vídeos, temporada mais comum, menor e maior episódio, área)
    struct Group {
        count: usize,
        seasons: HashMap<u32, usize>,
        min_ep: Option<u32>,
        max_ep: Option<u32>,
    }
    let mut groups: HashMap<&str, Group> = HashMap::new();
    for f in idx.files.iter().filter(|f| f.rel.starts_with(&pre) && !f.rel.split('/').any(is_hidden)) {
        let g = groups.entry(parent_rel(&f.rel)).or_insert(Group {
            count: 0,
            seasons: HashMap::new(),
            min_ep: None,
            max_ep: None,
        });
        g.count += 1;
        if let Some(s) = season_of(series, &f.rel) {
            *g.seasons.entry(s).or_default() += 1;
        }
        if let Some(e) = parse_name(f.name(), true).episode {
            g.min_ep = Some(g.min_ep.map_or(e, |m| m.min(e)));
            g.max_ep = Some(g.max_ep.map_or(e, |m| m.max(e)));
        }
    }
    if groups.is_empty() {
        return (series.to_string(), "pasta com o mesmo nome".into());
    }
    let season_of_group = |g: &Group| g.seasons.iter().max_by_key(|(_, n)| **n).map(|(s, _)| *s);

    if let Some(s) = p.season {
        let best = groups
            .iter()
            .filter(|(_, g)| season_of_group(g) == Some(s))
            .max_by(|a, b| a.1.count.cmp(&b.1.count).then_with(|| b.0.cmp(a.0)));
        if let Some((rel, _)) = best {
            return (rel.to_string(), format!("mesma temporada ({s})"));
        }
        // Temporada nova: fica na série (a pasta da temporada vem junto, se for uma pasta).
        return (series.to_string(), format!("temporada {s} ainda não está no HD"));
    }
    if let Some(e) = p.episode {
        // Pasta cujo intervalo de episódios contém ou fica mais perto do episódio.
        let dist = |g: &Group| match (g.min_ep, g.max_ep) {
            (Some(lo), Some(hi)) if (lo..=hi).contains(&e) => 0,
            (Some(lo), Some(hi)) => lo.abs_diff(e).min(hi.abs_diff(e)),
            _ => u32::MAX,
        };
        if let Some((rel, g)) = groups.iter().filter(|(_, g)| dist(g) != u32::MAX).min_by(|a, b| {
            dist(a.1).cmp(&dist(b.1)).then_with(|| b.1.max_ep.cmp(&a.1.max_ep)).then(a.0.cmp(b.0))
        }) {
            let why = if dist(g) == 0 {
                format!("episódios {}–{} estão aí", g.min_ep.unwrap_or(0), g.max_ep.unwrap_or(0))
            } else {
                format!("episódios mais próximos ({}–{})", g.min_ep.unwrap_or(0), g.max_ep.unwrap_or(0))
            };
            return (rel.to_string(), why);
        }
    }
    (series.to_string(), "pasta com o mesmo nome".into())
}

/// Sugere onde pôr `name` (arquivo ou pasta do PC). `None` se nada no HD se parece com ele.
pub fn suggest(idx: &MediaIndex, name: &str, is_dir: bool) -> Option<Suggestion> {
    let p = parse_name(name, !is_dir);
    let all = folders(idx);
    let series = find_series(&all, &p.title)?;
    let series_title = base_name(series.rel);

    let (dest, reason) = if is_dir {
        if p.season.is_none() && p.episode.is_none() {
            // A mesma série (ex.: "Breaking Bad [1080p]"): junta com a pasta que já existe.
            (parent_rel(series.rel).to_string(), format!("junta com \"{series_title}\""))
        } else {
            // Uma temporada ou parte da série: vai para dentro dela.
            (series.rel.to_string(), format!("parte de \"{series_title}\""))
        }
    } else {
        let (rel, why) = pick_episode_folder(idx, series.rel, &p);
        (rel, format!("parecido com \"{series_title}\": {why}"))
    };
    let area = majority_area(idx, if dest.is_empty() { series.rel } else { &dest });
    Some(Suggestion { area, dest, reason })
}
