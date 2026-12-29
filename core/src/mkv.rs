//! Legenda PT-BR como padrão nos MKVs do PC, antes do envio (só desktop).
//!
//! Usa o MKVToolNix: `mkvmerge -J` lê as faixas, `mkvextract` tira o texto das legendas e
//! `mkvpropedit` troca a marca de padrão no próprio cabeçalho (nada é regravado nem removido).
//!
//! A faixa é reconhecida pelo nome e pelo idioma marcados no arquivo e, quando eles não dizem
//! claramente "PT-BR", pelo **texto**: palavras frequentes separam português de outros idiomas,
//! e o jeito de falar (você, "está fazendo" / estás, "está a fazer") separa Brasil de Portugal.

use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MkvError {
    /// O MKVToolNix não está instalado (ou não está no PATH).
    MissingTool,
    NotMatroska,
    Failed(String),
}

impl fmt::Display for MkvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MkvError::MissingTool => f.write_str("Instale o MKVToolNix para ajustar legendas"),
            MkvError::NotMatroska => f.write_str("Não é um arquivo MKV válido"),
            MkvError::Failed(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for MkvError {}

pub type MkvResult<T> = Result<T, MkvError>;

/// Uma faixa de legenda.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubTrack {
    /// ID do mkvmerge/mkvextract (muda de arquivo para arquivo).
    pub id: u64,
    pub uid: u64,
    pub codec: String,
    /// Idioma marcado: o IETF (`pt-BR`) se houver, senão o antigo (`por`).
    pub lang: String,
    pub name: String,
    pub default: bool,
    pub forced: bool,
}

impl SubTrack {
    /// PGS e VobSub são imagens: só dá para reconhecer pelo nome e idioma.
    fn is_text(&self) -> bool {
        self.codec.starts_with("S_TEXT/")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Brazil,
    /// Português, sem indício claro de qual.
    Unknown,
    Portugal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Portuguese(Dialect),
    Other,
    /// Sem indícios suficientes.
    Unclear,
}

/// Como a faixa foi reconhecida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    /// Nome ou idioma marcados no arquivo.
    Tags,
    /// O texto da legenda.
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Found {
        id: u64,
        dialect: Dialect,
        evidence: Evidence,
    },
    /// Mais de uma candidata, diferentes e nenhuma ativa: o usuário escolhe.
    Ambiguous(Vec<u64>),
    NotFound,
}

// ── MKVToolNix ─────────────────────────────────────────────────

fn tool(name: &str) -> PathBuf {
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(dir) = std::env::var_os(var) {
                let p = Path::new(&dir).join("MKVToolNix").join(format!("{name}.exe"));
                if p.is_file() {
                    return p;
                }
            }
        }
    }
    PathBuf::from(name)
}

fn run(name: &str, args: &[OsString]) -> MkvResult<Output> {
    let mut cmd = Command::new(tool(name));
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => MkvError::MissingTool,
        _ => MkvError::Failed(format!("Não consegui rodar o {name}: {e}")),
    })?;
    // 0 = ok, 1 = terminou com avisos, 2 = erro.
    if matches!(out.status.code(), Some(0 | 1)) {
        return Ok(out);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let msg = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("erro desconhecido");
    Err(MkvError::Failed(format!("{name}: {}", msg.trim())))
}

/// O MKVToolNix está instalado?
pub fn available() -> bool {
    ["mkvmerge", "mkvextract", "mkvpropedit"].iter().all(|t| run(t, &["--version".into()]).is_ok())
}

/// Lê as faixas de legenda.
pub fn subtitles(path: &Path) -> MkvResult<Vec<SubTrack>> {
    let out = run("mkvmerge", &["-J".into(), path.into()])?;
    let json: Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| MkvError::Failed(format!("Resposta inesperada do mkvmerge: {e}")))?;
    if json["container"]["type"] != "Matroska" {
        return Err(MkvError::NotMatroska);
    }
    let tracks = json["tracks"].as_array().map(Vec::as_slice).unwrap_or_default();
    Ok(tracks.iter().filter(|t| t["type"] == "subtitles").filter_map(parse_track).collect())
}

fn parse_track(t: &Value) -> Option<SubTrack> {
    let p = &t["properties"];
    let text = |k: &str| p[k].as_str().unwrap_or_default().to_string();
    let flag = |k: &str| p[k].as_bool().unwrap_or(false);
    let ietf = text("language_ietf");
    Some(SubTrack {
        id: t["id"].as_u64()?,
        uid: p["uid"].as_u64()?,
        codec: text("codec_id"),
        lang: if ietf.is_empty() || ietf == "und" { text("language") } else { ietf },
        name: text("track_name"),
        default: flag("default_track"),
        forced: flag("forced_track"),
    })
}

/// Texto das falas das faixas `ids`, na mesma ordem.
fn extract(path: &Path, ids: &[u64]) -> MkvResult<Vec<String>> {
    let tmp_err = |e: io::Error| MkvError::Failed(format!("Erro na pasta temporária: {e}"));
    let dir = tempfile::tempdir().map_err(tmp_err)?;
    let mut args: Vec<OsString> = vec!["-q".into(), path.into(), "tracks".into()];
    for id in ids {
        let mut a = OsString::from(format!("{id}:"));
        a.push(dir.path().join(id.to_string()));
        args.push(a);
    }
    run("mkvextract", &args)?;
    ids.iter()
        .map(|id| match std::fs::read(dir.path().join(id.to_string())) {
            Ok(b) => Ok(dialogue(&String::from_utf8_lossy(&b))),
            // Faixa vazia: o mkvextract pode não criar o arquivo.
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(tmp_err(e)),
        })
        .collect()
}

// ── Reconhecimento ─────────────────────────────────────────────

macro_rules! re {
    ($s:expr) => {
        LazyLock::new(|| Regex::new($s).unwrap())
    };
}

static NAME_BR: LazyLock<Regex> = re!(r"(?i)bra[sz]il|\bpt[-_ ]?br\b|\bbr\b");
static NAME_PT_PT: LazyLock<Regex> =
    re!(r"(?i)\bportugal\b|\bpt[-_ ]?pt\b|europeu|portugu.*\beuropean\b|\beuropean portugu");
static NAME_PT: LazyLock<Regex> = re!(r"(?i)portugu[eê]s|\bpt\b");
/// Só placas, músicas ou trechos: não serve como legenda principal.
static NAME_PARTIAL: LazyLock<Regex> = re!(
    r"(?i)\bsigns?\b|\bsongs?\b|\bforced\b|\bfor[cç]ad[ao]s?\b|\bplacas\b|\bletreiros\b|\bm[uú]sicas\b|coment[aá]rio|commentary"
);
static NAME_FULL: LazyLock<Regex> = re!(r"(?i)\bfull\b|\bcomplet[ao]\b");

static MARKUP: LazyLock<Regex> = re!(r"\{[^}]*\}|<[^>]*>|\\[Nnh]");
static WORD: LazyLock<Regex> = re!(r"[\p{L}\p{M}]+");
static BR_FORMS: LazyLock<Regex> =
    re!(r"\bvocês?\b|\ba gente\b|\b(?:estou|está|estão|estava|estavam|tô|tá) \p{L}+[aei]ndo\b");
static PT_FORMS: LazyLock<Regex> = re!(
    r"\b(?:estás|tens|queres|podes|fazes|sabes|foste|és|connosco|facto|telemóvel|autocarro|rapariga|percebes)\b|\b(?:estou|está|estás|estão|estava|estavam|estamos) a \p{L}+[aei]r\b"
);

/// Palavras frequentes por idioma (o português é o primeiro).
static COMMON: LazyLock<Vec<HashSet<&'static str>>> = LazyLock::new(|| {
    [
        "não você vocês uma um com em ele ela isso está estou são também muito mas foi nem eu meu minha \
         seu sua do da dos das ao na no nos já então aqui quem sim tem vai fazer",
        "el los las una y pero yo usted ustedes está estoy muy con en eso ella él del al lo le sí también \
         qué hay hacer mi su es por favor aquí quién tiene va fue ni",
        "the and you is are was to of it that this i he she we they not what have do in my your for with be no",
        "le les des et vous je est une pas que ne ce il elle nous dans avec mais pour sur du au qui oui",
        "il gli di che non è sono una per con ma io lei lui questo del della sì mi ho hai cosa anche",
    ]
    .iter()
    .map(|l| l.split_whitespace().collect())
    .collect()
});

/// Menos palavras que isso não dá para reconhecer.
const MIN_WORDS: usize = 40;
/// Fração mínima de palavras frequentes, e a vantagem sobre o segundo idioma. Em legendas
/// reais o português ficou acima de 0,19, com vantagem acima de 0,15.
const MIN_SCORE: f32 = 0.12;
const MIN_MARGIN: f32 = 0.05;

/// Só as falas de um SRT/VTT ou ASS/SSA, sem tempos nem formatação.
fn dialogue(raw: &str) -> String {
    let ass = raw.contains("[Events]");
    let mut out = String::new();
    for line in raw.lines() {
        let line = line.trim();
        let text = if ass {
            // Dialogue: camada,início,fim,estilo,nome,3 margens,efeito,texto
            let Some(t) = line.strip_prefix("Dialogue:").and_then(|l| l.splitn(10, ',').nth(9)) else {
                continue;
            };
            t
        } else if line.contains("-->") || line.chars().all(|c| c.is_ascii_digit()) {
            continue;
        } else {
            line
        };
        out.push_str(&MARKUP.replace_all(text, " "));
        out.push('\n');
    }
    out
}

fn word_count(text: &str) -> usize {
    WORD.find_iter(text).count()
}

/// Reconhece o idioma pelas falas.
pub fn language_of_text(text: &str) -> Language {
    let text = text.to_lowercase();
    let mut hits = vec![0usize; COMMON.len()];
    let mut total = 0;
    for w in WORD.find_iter(&text) {
        total += 1;
        for (n, set) in COMMON.iter().enumerate() {
            hits[n] += set.contains(w.as_str()) as usize;
        }
    }
    if total < MIN_WORDS {
        return Language::Unclear;
    }
    let score = |n: usize| hits[n] as f32 / total as f32;
    let pt = score(0);
    let other = (1..hits.len()).map(score).fold(0.0, f32::max);
    if pt >= MIN_SCORE && pt - other >= MIN_MARGIN {
        let (br, eu) = (BR_FORMS.find_iter(&text).count(), PT_FORMS.find_iter(&text).count());
        Language::Portuguese(if br >= 2 && br > eu * 2 {
            Dialect::Brazil
        } else if eu >= 2 && eu > br * 2 {
            Dialect::Portugal
        } else {
            Dialect::Unknown
        })
    } else if other >= MIN_SCORE && other - pt >= MIN_MARGIN {
        Language::Other
    } else {
        Language::Unclear
    }
}

/// Reconhece o idioma pelo nome e pela marcação da faixa.
fn language_of_tags(t: &SubTrack) -> Language {
    let lang = t.lang.to_ascii_lowercase().replace('_', "-");
    let pt_tag = lang == "por" || lang == "pt" || lang.starts_with("pt-");
    let pt = pt_tag || NAME_PT.is_match(&t.name);
    // "BR" sozinho no nome de uma faixa de outro idioma não basta (pode ser "BluRay").
    if lang == "pt-br" || NAME_BR.is_match(&t.name) && (pt || matches!(lang.as_str(), "" | "und")) {
        Language::Portuguese(Dialect::Brazil)
    } else if lang == "pt-pt" || pt && NAME_PT_PT.is_match(&t.name) {
        Language::Portuguese(Dialect::Portugal)
    } else if pt {
        Language::Portuguese(Dialect::Unknown)
    } else if matches!(lang.as_str(), "" | "und") {
        Language::Unclear
    } else {
        Language::Other
    }
}

/// As faixas `a` e `b` têm praticamente as mesmas palavras?
fn same_text(texts: &[Option<String>], a: usize, b: usize) -> bool {
    let vocab = |n: usize| -> Option<HashSet<String>> {
        let t = texts.get(n)?.as_deref()?.to_lowercase();
        Some(WORD.find_iter(&t).map(|w| w.as_str().to_string()).collect())
    };
    let (Some(a), Some(b)) = (vocab(a), vocab(b)) else { return false };
    let common = a.intersection(&b).count();
    common > 0 && common * 10 >= a.union(&b).count() * 9
}

/// Escolhe a faixa PT-BR. `texts` tem as falas de cada faixa (`None` = não extraídas).
pub fn choose(tracks: &[SubTrack], texts: &[Option<String>]) -> Choice {
    let words: Vec<Option<usize>> =
        (0..tracks.len()).map(|n| texts.get(n).and_then(|t| t.as_deref()).map(word_count)).collect();
    let longest = words.iter().flatten().copied().max().unwrap_or(0);

    let mut found: Vec<(Dialect, Evidence, usize)> = Vec::new();
    for (n, t) in tracks.iter().enumerate() {
        // Faixa forçada com tanto texto quanto as completas é só marcação errada.
        let partial = !NAME_FULL.is_match(&t.name)
            && (NAME_PARTIAL.is_match(&t.name) || t.forced && words[n].is_none_or(|w| w * 2 < longest));
        if partial {
            continue;
        }
        let tags = language_of_tags(t);
        let text = texts.get(n).and_then(|t| t.as_deref()).map_or(Language::Unclear, language_of_text);
        match (tags, text) {
            // O texto desmente a marcação.
            (_, Language::Other) => {}
            // Quem marcou "Brasil"/"Portugal" sabe melhor que a contagem de palavras.
            (Language::Portuguese(d), _) if d != Dialect::Unknown => found.push((d, Evidence::Tags, n)),
            (_, Language::Portuguese(d)) => found.push((d, Evidence::Text, n)),
            (Language::Portuguese(d), _) => found.push((d, Evidence::Tags, n)),
            _ => {}
        }
    }

    for want in [Dialect::Brazil, Dialect::Unknown, Dialect::Portugal] {
        let mut same: Vec<_> = found.iter().filter(|f| f.0 == want).collect();
        // Uma faixa com bem menos texto que a outra é parcial, mesmo sem dizer no nome.
        let most = same.iter().filter_map(|f| words[f.2]).max().unwrap_or(0);
        same.retain(|f| words[f.2].is_none_or(|w| w * 2 >= most));
        match same[..] {
            [] => continue,
            [&(dialect, evidence, n)] => return Choice::Found { id: tracks[n].id, dialect, evidence },
            [first, ref rest @ ..] => {
                // Fica a que já está ativa. Sem nenhuma ativa, a primeira, se for a mesma legenda
                // em dois formatos (ASS e SRT).
                let active = same.iter().copied().find(|f| tracks[f.2].default);
                let equal = || rest.iter().all(|f| same_text(texts, first.2, f.2)).then_some(first);
                return match active.or_else(equal) {
                    Some(&(dialect, evidence, n)) => Choice::Found { id: tracks[n].id, dialect, evidence },
                    None => Choice::Ambiguous(same.iter().map(|f| tracks[f.2].id).collect()),
                };
            }
        }
    }
    Choice::NotFound
}

/// Acha a legenda PT-BR de um arquivo. Só extrai o texto (lê o arquivo inteiro) se o nome e o
/// idioma marcados não apontarem uma única faixa PT-BR.
pub fn find_ptbr(path: &Path, tracks: &[SubTrack]) -> MkvResult<Choice> {
    let by_tags = choose(tracks, &[]);
    let tagged =
        tracks.iter().filter(|t| language_of_tags(t) == Language::Portuguese(Dialect::Brazil)).count();
    if tagged == 1 && matches!(by_tags, Choice::Found { dialect: Dialect::Brazil, .. }) {
        return Ok(by_tags);
    }
    let ids: Vec<u64> = tracks.iter().filter(|t| t.is_text()).map(|t| t.id).collect();
    if ids.is_empty() {
        return Ok(by_tags);
    }
    let mut extracted = extract(path, &ids)?.into_iter();
    let texts: Vec<Option<String>> =
        tracks.iter().map(|t| if t.is_text() { extracted.next() } else { None }).collect();
    Ok(choose(tracks, &texts))
}

// ── Troca da padrão ────────────────────────────────────────────

/// `id` já é a única legenda padrão?
pub fn is_only_default(tracks: &[SubTrack], id: u64) -> bool {
    tracks.iter().all(|t| t.default == (t.id == id))
}

/// Deixa `id` como única legenda padrão, editando só o cabeçalho do arquivo.
/// Devolve `false` se já estava assim (o arquivo não é tocado).
pub fn set_default(path: &Path, id: u64) -> MkvResult<bool> {
    // Relê: o arquivo pode ter mudado desde a análise.
    let tracks = subtitles(path)?;
    if !tracks.iter().any(|t| t.id == id) {
        return Err(MkvError::Failed("A legenda escolhida não existe mais no arquivo".into()));
    }
    if is_only_default(&tracks, id) {
        return Ok(false);
    }
    let mut args: Vec<OsString> = vec![path.into()];
    for t in &tracks {
        args.push("--edit".into());
        args.push(format!("track:={}", t.uid).into());
        args.push("--set".into());
        args.push(format!("flag-default={}", (t.id == id) as u8).into());
    }
    run("mkvpropedit", &args)?;
    if is_only_default(&subtitles(path)?, id) {
        Ok(true)
    } else {
        Err(MkvError::Failed("O mkvpropedit terminou, mas a legenda padrão não mudou".into()))
    }
}
