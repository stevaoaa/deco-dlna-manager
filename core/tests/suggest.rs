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
