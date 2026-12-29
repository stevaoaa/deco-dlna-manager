//! Legenda PT-BR padrão. Os testes com arquivos precisam do MKVToolNix (sem ele, são pulados).

use deco_core::mkv::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const BR: &str = "Você não sabe o que está fazendo aqui. Eu não vou deixar você sair com ele.\n\
    A gente tem que ir embora agora, mas ela não quer. Vocês são muito teimosos!\n\
    Isso não é um problema meu. Quem foi que fez isso com a sua casa?\n\
    Eu estou falando sério, então vai logo e não olha para trás.";
const BR2: &str = "Cê nem faz ideia do que anda aprontando, né? Você fica, ela vai embora.\n\
    Está ficando tarde e vocês continuam discutindo com ela. Que gente cabeça-dura!\n\
    O problema é seu, não meu. Quem destruiu a sua sala, então?\n\
    Está achando que é brincadeira? Corre, sem parar em nenhum lugar.";
const PT: &str = "Tu não sabes o que estás a fazer aqui. Eu não vou deixar que saias com ele.\n\
    Tens de ir embora agora, mas ela não quer. És muito teimoso, de facto!\n\
    Isso não é um problema meu. Quem foi que fez isso com a tua casa?\n\
    Eu estou a falar a sério, então vai e não olhes. Ela vem connosco.";
const ES: &str = "No sabes lo que estás haciendo aquí. Yo no voy a dejar que salgas con él.\n\
    Tenemos que irnos ahora, pero ella no quiere. ¡Ustedes son muy tercos!\n\
    Eso no es un problema mío. ¿Quién fue el que hizo eso con su casa?\n\
    Estoy hablando en serio, así que vete y no mires para atrás.";
const EN: &str = "You do not know what you are doing here. I will not let you leave with him.\n\
    We have to go now, but she does not want to. You are all so stubborn!\n\
    That is not my problem. Who was it that did this to your house?\n\
    I am being serious, so go and do not look back at the house.";

fn track(id: u64, lang: &str, name: &str) -> SubTrack {
    SubTrack {
        id,
        uid: id + 100,
        codec: "S_TEXT/UTF8".into(),
        lang: lang.into(),
        name: name.into(),
        ..Default::default()
    }
}

fn pick(tracks: &[SubTrack], texts: &[&str]) -> Choice {
    choose(tracks, &texts.iter().map(|t| Some(t.to_string())).collect::<Vec<_>>())
}

fn found(id: u64, dialect: Dialect, evidence: Evidence) -> Choice {
    Choice::Found { id, dialect, evidence }
}

#[test]
fn reconhece_pelo_texto() {
    assert_eq!(language_of_text(BR), Language::Portuguese(Dialect::Brazil));
    assert_eq!(language_of_text(PT), Language::Portuguese(Dialect::Portugal));
    assert_eq!(language_of_text(ES), Language::Other);
    assert_eq!(language_of_text(EN), Language::Other);
    assert_eq!(language_of_text("Não. Você?"), Language::Unclear);
}

#[test]
fn reconhece_pelas_marcacoes() {
    for (lang, name) in [("pt-BR", ""), ("por", "Brazilian"), ("und", "PT-BR"), ("por", "Português (Brasil)")]
    {
        let t = [track(2, "eng", "English"), track(3, lang, name)];
        assert_eq!(choose(&t, &[]), found(3, Dialect::Brazil, Evidence::Tags), "{lang} {name}");
    }
    let t = [track(2, "pt-PT", ""), track(3, "pt-BR", "")];
    assert_eq!(choose(&t, &[]), found(3, Dialect::Brazil, Evidence::Tags));
    assert_eq!(choose(&[track(2, "eng", "BR rip")], &[]), Choice::NotFound);
}

#[test]
fn usa_o_texto_quando_faltam_marcacoes() {
    let t = [track(2, "eng", ""), track(3, "und", ""), track(4, "spa", "")];
    assert_eq!(pick(&t, &[EN, BR, ES]), found(3, Dialect::Brazil, Evidence::Text));
    // Idioma marcado errado.
    let t = [track(2, "por", ""), track(3, "eng", "")];
    assert_eq!(pick(&t, &[ES, BR]), found(3, Dialect::Brazil, Evidence::Text));
    // Duas "por" sem nome: a brasileira ganha.
    let t = [track(2, "por", ""), track(3, "por", "")];
    assert_eq!(pick(&t, &[PT, BR]), found(3, Dialect::Brazil, Evidence::Text));
}

#[test]
fn ignora_faixas_parciais_e_nao_chuta() {
    let long = BR.repeat(5);
    let t = [track(2, "por", "Signs & Songs"), track(3, "por", "")];
    assert_eq!(pick(&t, &[BR, &long]), found(3, Dialect::Brazil, Evidence::Text));
    let t = [track(2, "por", ""), track(3, "por", "")];
    assert_eq!(pick(&t, &[BR, &long]), found(3, Dialect::Brazil, Evidence::Text));
    // Duas PT-BR: fica a já ativa. Nenhuma ativa: a primeira se forem iguais, senão o usuário escolhe.
    assert_eq!(pick(&t, &[BR, BR2]), Choice::Ambiguous(vec![2, 3]));
    assert_eq!(pick(&t, &[BR, BR]), found(2, Dialect::Brazil, Evidence::Text));
    let t2 = [t[0].clone(), SubTrack { default: true, ..t[1].clone() }];
    assert_eq!(pick(&t2, &[BR, BR]), found(3, Dialect::Brazil, Evidence::Text));
    assert_eq!(pick(&t2, &[BR, BR2]), found(3, Dialect::Brazil, Evidence::Text));
    // Ativa, mas só um trecho: a completa ganha.
    assert_eq!(pick(&t2, &[&long, BR]), found(2, Dialect::Brazil, Evidence::Text));
    // Forçada por engano: tem o texto todo.
    let t = [track(2, "eng", ""), SubTrack { forced: true, ..track(3, "por", "") }];
    assert_eq!(pick(&t, &[EN, BR]), found(3, Dialect::Brazil, Evidence::Text));
    assert_eq!(pick(&[track(2, "eng", ""), track(3, "spa", "")], &[EN, ES]), Choice::NotFound);
}

fn srt(dir: &Path, name: &str, text: &str) -> PathBuf {
    let p = dir.join(name);
    let cues: String = text
        .lines()
        .enumerate()
        .map(|(n, l)| format!("{}\n00:00:{:02},000 --> 00:00:{:02},500\n<i>{l}</i>\n\n", n + 1, n, n))
        .collect();
    std::fs::write(&p, cues).unwrap();
    p
}

#[test]
fn troca_a_padrao_num_mkv() {
    if !available() {
        eprintln!("MKVToolNix não instalado: teste pulado");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mkv = dir.path().join("Série - 01 [x].mkv");
    let ok = Command::new("mkvmerge")
        .args(["-q", "-o"])
        .arg(&mkv)
        .args(["--language", "0:eng", "--default-track-flag", "0:yes"])
        .arg(srt(dir.path(), "en.srt", EN))
        .args(["--language", "0:und", "--default-track-flag", "0:yes"])
        .arg(srt(dir.path(), "br.srt", BR))
        .args(["--language", "0:spa", "--default-track-flag", "0:no"])
        .arg(srt(dir.path(), "es.srt", ES))
        .status()
        .unwrap();
    assert!(ok.success());

    let before = subtitles(&mkv).unwrap();
    assert_eq!(before.iter().map(|t| t.default).collect::<Vec<_>>(), [true, true, false]);
    let choice = find_ptbr(&mkv, &before).unwrap();
    assert_eq!(choice, found(1, Dialect::Brazil, Evidence::Text));

    assert!(set_default(&mkv, 1).unwrap());
    let after = subtitles(&mkv).unwrap();
    assert!(is_only_default(&after, 1));
    // Nenhuma faixa some nem muda de idioma ou nome.
    let rest =
        |v: &[SubTrack]| v.iter().map(|t| SubTrack { default: false, ..t.clone() }).collect::<Vec<_>>();
    assert_eq!(rest(&before), rest(&after));

    let bytes = std::fs::read(&mkv).unwrap();
    assert!(!set_default(&mkv, 1).unwrap(), "já estava certo");
    assert_eq!(std::fs::read(&mkv).unwrap(), bytes);
    assert!(set_default(&mkv, 99).is_err());

    let fake = dir.path().join("falso.mkv");
    std::fs::write(&fake, "nada").unwrap();
    assert!(subtitles(&fake).is_err());
}

/// Só leitura: mostra a escolha para cada MKV de uma pasta.
/// `DECO_MKV_DIR=~/Vídeos cargo test -p deco-core --test mkv -- --ignored --nocapture`
#[test]
#[ignore]
fn analisa_uma_pasta() {
    fn walk(d: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out)
            } else if p.extension().is_some_and(|x| x == "mkv") {
                out.push(p)
            }
        }
    }
    let mut files = Vec::new();
    walk(Path::new(&std::env::var("DECO_MKV_DIR").expect("DECO_MKV_DIR")), &mut files);
    files.sort();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(f) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let t = subtitles(f).unwrap();
                    let c = find_ptbr(f, &t).unwrap();
                    let right = matches!(c, Choice::Found { id, .. } if is_only_default(&t, id));
                    println!("{c:?} | padrão certa: {right} | {}", f.file_name().unwrap().to_string_lossy());
                }
            });
        }
    });
}
