//! Sugestão de destino pelo nome do download.

use deco_core::suggest::{Suggestion, parse_name, suggest};
use deco_core::*;

fn index(files: &[(Area, &str)]) -> MediaIndex {
    let mut idx = MediaIndex::default();
    for (area, rel) in files {
        idx.files.push(VideoFile { area: *area, rel: rel.to_string(), size: 1, mtime: 0 });
        let mut p = parent_rel(rel);
        while !p.is_empty() {
            idx.dirs.insert(DirRef::new(*area, p));
            p = parent_rel(p);
        }
    }
    idx
}

fn library() -> MediaIndex {
    use Area::*;
    index(&[
        (Videos, "One Piece/10 Wano/Ep 980.mkv"),
        (Videos, "One Piece/10 Wano/Ep 1085.mkv"),
        (Arquivo, "One Piece/11 Egghead/Ep 1086.mkv"),
        (Arquivo, "One Piece/11 Egghead/Ep 1120.mkv"),
        (Videos, "Frieren/Temporada 01/Frieren S01E01.mkv"),
        (Videos, "Frieren/Temporada 01/Frieren S01E28.mkv"),
        (Arquivo, "Frieren/Temporada 02/Frieren S02E01.mkv"),
        (Videos, "Filmes/Matrix/Matrix (1999).mkv"),
        (Arquivo, "Vinland Saga (2019)/S01/Ep 01.mkv"),
        (Videos, "Ação e Aventura/Duro de Matar.mkv"),
        (Videos, "Breaking Bad/S05/Breaking.Bad.S05E15.mkv"),
        // Episódios cujo título não é o nome de nenhuma pasta.
        (
            Videos,
            "Anime/DB Super/2026 - Arco 1 - Beerus/[Kyoshiro] Dragon Ball Super Berrus - Episódio 01 [WEB-DL] [1080p].mkv",
        ),
        (
            Videos,
            "Anime/DB Super/2026 - Arco 1 - Beerus/[Kyoshiro] Dragon Ball Super Berrus - Episódio 10 [WEB-DL] [1080p].mkv",
        ),
        (
            Arquivo,
            "Anime/DB Super/Arco 1 - Beerus/[Kyoshiro Fansub] - Dragon Ball SUPER - Episódio 001 [HDTV-720p].mkv",
        ),
        (
            Arquivo,
            "Anime/DB Super/Arco 1 - Beerus/[Kyoshiro Fansub] - Dragon Ball SUPER - Episódio 014 [HDTV-720p].mkv",
        ),
        (
            Arquivo,
            "Anime/DBZ/Arco 02 - Freza/[Kyoshiro] Dragon Ball Z - Episódio 039v3 [Blu-Ray] [1080p].mkv",
        ),
        (
            Arquivo,
            "Anime/DBZ/Arco 03 - Garlic Jr/[Kyoshiro] Dragon Ball Z - Episódio 108v2 [Blu-Ray] [1080p].mkv",
        ),
        // Um episódio enviado por engano para a raiz não atrai os próximos.
        (Videos, "[Kyoshiro] Dragon Ball Super Berrus - Episódio 11 [WEB-DL] [1080p].mkv"),
    ])
}

fn sug(name: &str, is_dir: bool) -> Option<Suggestion> {
    suggest(&library(), name, is_dir)
}

fn dest(name: &str, is_dir: bool) -> Option<(Area, String)> {
    sug(name, is_dir).map(|s| (s.area, s.dest))
}

#[test]
fn parses_common_release_names() {
    let p = parse_name("[SubsPlease] One Piece - 1120 (1080p) [ABCD1234].mkv", true);
    assert_eq!((p.title.as_str(), p.season, p.episode), ("one piece", None, Some(1120)));
    let p = parse_name("Frieren.S02E03.1080p.WEB-DL.x265.mkv", true);
    assert_eq!((p.title.as_str(), p.season, p.episode), ("frieren", Some(2), Some(3)));
    let p = parse_name("The.Office.US.2x05.HDTV.mkv", true);
    assert_eq!((p.title.as_str(), p.season, p.episode), ("the office us", Some(2), Some(5)));
    let p = parse_name("Vinland Saga (2019) Temporada 2 [Dual]", false);
    assert_eq!((p.title.as_str(), p.season), ("vinland saga", Some(2)));
    let p = parse_name("Matrix.1999.2160p.UHD.mkv", true);
    assert_eq!((p.title.as_str(), p.episode), ("matrix", None));
    assert_eq!(parse_name("Ação.e.Aventura", false).title, "acao e aventura");
    assert_eq!(parse_name("Ep 154.mkv", true).title, "");
    assert_eq!(parse_name("11 Egghead", false).title, "egghead");
    let p = parse_name("[MDAN] Boku no Hero Academia 2 - 14 [ECCBE1E0].mkv", true);
    assert_eq!((p.title.as_str(), p.season, p.episode), ("boku no hero academia", Some(2), Some(14)));
    assert_eq!(parse_name("[MDAN] Boku no Hero Academia 2 - 14.mkv", true).group.as_deref(), Some("mdan"));
    let p = parse_name("[Kyoshiro] Dragon Ball Z - Episódio 039v3 [Blu-Ray] [1080p].mkv", true);
    assert_eq!((p.title.as_str(), p.episode), ("dragon ball z", Some(39)));
    let p = parse_name("[Kyoshiro Fansub] - Dragon Ball - Filme 01 - A Lenda de Shenlong [1986].mkv", true);
    assert_eq!((p.title.as_str(), p.episode), ("dragon ball", None));
}

#[test]
fn episode_goes_to_the_folder_with_the_nearest_episodes() {
    // Numeração absoluta: 1121 fica logo depois de Egghead (oculto).
    assert_eq!(dest("One.Piece.1121.1080p.mkv", false), Some((Area::Arquivo, "One Piece/11 Egghead".into())));
    assert_eq!(
        dest("[Grupo] One Piece - 1000 [720p].mkv", false),
        Some((Area::Videos, "One Piece/10 Wano".into()))
    );
    let s = sug("One.Piece.1121.mkv", false).unwrap();
    assert!(s.reason.contains("One Piece"), "{}", s.reason);
}

#[test]
fn episode_goes_to_the_same_season() {
    assert_eq!(dest("Frieren.S02E05.1080p.mkv", false), Some((Area::Arquivo, "Frieren/Temporada 02".into())));
    assert_eq!(dest("Frieren S01E02.mkv", false), Some((Area::Videos, "Frieren/Temporada 01".into())));
    // Temporada que ainda não existe: fica na série.
    assert_eq!(dest("Frieren.S03E01.mkv", false), Some((Area::Videos, "Frieren".into())));
    // Temporada vinda do nome do arquivo (pasta S05).
    assert_eq!(dest("Breaking.Bad.S05E16.mkv", false), Some((Area::Videos, "Breaking Bad/S05".into())));
}

#[test]
fn episode_goes_next_to_videos_with_the_same_name() {
    let beerus = "Anime/DB Super/2026 - Arco 1 - Beerus";
    let s = sug("[Kyoshiro] Dragon Ball Super Berrus - Episódio 11 [WEB-DL] [1080p].mkv", false).unwrap();
    assert_eq!((s.area, s.dest.as_str()), (Area::Videos, beerus));
    assert!(s.reason.contains("1–10"), "{}", s.reason);
    // Outro lançamento da mesma série: o título é outro, então vai para a pasta dele.
    assert_eq!(
        dest("[Kyoshiro Fansub] - Dragon Ball SUPER - Episódio 002 [HDTV-720p].mkv", false),
        Some((Area::Arquivo, "Anime/DB Super/Arco 1 - Beerus".into()))
    );
    // Versões (`039v3`) contam como episódio.
    assert_eq!(
        dest("[Kyoshiro] Dragon Ball Z - Episódio 040 [Blu-Ray] [1080p].mkv", false),
        Some((Area::Arquivo, "Anime/DBZ/Arco 02 - Freza".into()))
    );
    assert_eq!(
        dest("[Kyoshiro] Dragon Ball Z - Episódio 109v2 [Blu-Ray] [1080p].mkv", false),
        Some((Area::Arquivo, "Anime/DBZ/Arco 03 - Garlic Jr".into()))
    );
    // Pasta com o próximo arco: ao lado do arco que já existe.
    assert_eq!(
        dest("[Kyoshiro] Dragon Ball Super Berrus - Arco 2 [1080p]", true),
        Some((Area::Videos, "Anime/DB Super".into()))
    );
}

#[test]
fn folders_join_or_go_inside_the_series() {
    // Temporada nova como pasta: entra na série.
    assert_eq!(dest("Vinland Saga S02 [1080p]", true), Some((Area::Arquivo, "Vinland Saga (2019)".into())));
    // A série inteira com outro sufixo: junta na mesma pasta-mãe.
    assert_eq!(dest("Breaking Bad [Completa]", true), Some((Area::Videos, String::new())));
    // Filme numa subpasta (Filmes/Matrix): vai para dentro dela.
    assert_eq!(dest("Matrix.1999.1080p.mkv", false), Some((Area::Videos, "Filmes/Matrix".into())));
}

#[test]
fn no_suggestion_without_a_real_match() {
    assert_eq!(dest("Nova Série (2025) [1080p]", true), None);
    assert_eq!(dest("Ep 01.mkv", false), None);
    assert_eq!(dest("Piece.of.Cake.mkv", false), None); // só uma palavra em comum não basta
    assert_eq!(dest("Curta Metragem.mp4", false), None);
}
