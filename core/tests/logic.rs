//! Port do `LogicTest.kt`: nomes, níveis e caminhos (iguais ao app e ao script).

use deco_core::*;

fn vf(area: Area, rel: &str, size: u64) -> VideoFile {
    VideoFile { area, rel: rel.into(), size, mtime: 0 }
}

#[test]
fn clean_folder_name_matches_script() {
    assert_eq!(clean_folder_name("Show (2020)"), "Show 2020");
    assert_eq!(clean_folder_name("[Anime] Sub!"), "Anime Sub");
    assert_eq!(clean_folder_name("A  +  B"), "A B");
    assert_eq!(clean_folder_name("..x.."), "x");
    assert_eq!(clean_folder_name("()"), "()"); // vazio → mantém o original
    assert_eq!(clean_folder_name("Ação & Aventura"), "Ação Aventura");
}

#[test]
fn hidden_videos_are_not_indexed() {
    assert!(is_indexed_video("Serie/S01/e1.mkv"));
    assert!(is_indexed_video("filme.MP4"));
    assert!(!is_indexed_video("Serie/S01/.e1.mkv"));
    assert!(!is_indexed_video("Serie/S01/._e1.mkv")); // AppleDouble do macOS
    assert!(!is_indexed_video("Serie/.extras/bonus.mkv"));
    assert!(!is_indexed_video(".oculta/x.mkv"));
    assert!(!is_indexed_video("Serie/S01/legenda.srt"));
}

#[test]
fn level_merges_active_and_archive() {
    let idx = MediaIndex {
        files: vec![
            vf(Area::Videos, "Serie A/S01/e1.mkv", 1),
            vf(Area::Videos, "Serie A/S01/e2.mkv", 1),
            vf(Area::Arquivo, "Serie A/S02/e1.mkv", 1),
            vf(Area::Arquivo, "Serie B/e1.mkv", 1),
            vf(Area::Videos, "filme.mp4", 1),
            vf(Area::Videos, ".oculta/x.mkv", 1),
        ],
        ..Default::default()
    };
    let root = idx.level("");
    let names: Vec<_> = root.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Serie A", "Serie B", LOOSE_NAME]);
    assert_eq!((root[0].active, root[0].inactive), (2, 1));
    assert!(root[0].partial());
    assert!(!root[1].fully_active());
    assert!(root[2].is_loose);
    let a = idx.level("Serie A");
    assert_eq!(a.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["S01", "S02"]);
    assert!(a[0].fully_active());
}

#[test]
fn level_sorts_case_insensitively() {
    let idx = MediaIndex {
        files: vec![vf(Area::Videos, "beta/x.mkv", 1), vf(Area::Videos, "Alfa/x.mkv", 1)],
        ..Default::default()
    };
    let names: Vec<_> = idx.level("").into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["Alfa", "beta"]);
}

#[test]
fn loose_files_lists_both_areas_of_one_level() {
    let idx = MediaIndex {
        files: vec![
            vf(Area::Videos, "Serie A/S01/e2.mkv", 2),
            vf(Area::Arquivo, "Serie A/S01/E1.mkv", 1),
            vf(Area::Videos, "Serie A/S01/.oculto.mkv", 1),
            vf(Area::Videos, "Serie A/S01/extras/x.mkv", 1),
            vf(Area::Videos, "filme.mp4", 1),
        ],
        ..Default::default()
    };
    let s01 = idx.loose_files("Serie A/S01");
    assert_eq!(s01.iter().map(|f| f.name()).collect::<Vec<_>>(), ["E1.mkv", "e2.mkv"]);
    assert_eq!(s01.iter().map(|f| f.area).collect::<Vec<_>>(), [Area::Arquivo, Area::Videos]);
    // Bate com a contagem da linha "(arquivos soltos)" do nível.
    let loose = idx.level("Serie A/S01").into_iter().find(|i| i.is_loose).unwrap();
    assert_eq!(loose.total(), s01.len());
    assert_eq!(idx.loose_files("").iter().map(|f| f.name()).collect::<Vec<_>>(), ["filme.mp4"]);
}

#[test]
fn path_conversions_match_script_format() {
    let share = smb_path(Area::Arquivo, "Serie/S01");
    assert_eq!(share, r".Arquivo\Serie\S01");
    assert_eq!(pc_path_of(&share), "/mnt/deco/.Arquivo/Serie/S01");
    assert_eq!(share_path_of_pc("/mnt/deco/.Arquivo/Serie/S01"), share);
    assert_eq!(area_rel_of(&share), Some((Area::Arquivo, "Serie/S01".into())));
    assert_eq!(area_rel_of("Videos"), Some((Area::Videos, String::new())));
    assert_eq!(area_rel_of(r"Outra\x"), None);
    assert_eq!(smb_path(Area::Videos, ""), "Videos");
    assert_eq!(parent_share(r"Videos\a\b"), r"Videos\a");
    assert_eq!(base_name(r"Videos\a\b"), "b");
    assert_eq!(base_name("a/b.mkv"), "b.mkv");
    assert_eq!(depth_of(""), 0);
    assert_eq!(depth_of(r"Videos\a"), 2);
}

#[test]
fn video_detection() {
    assert!(is_video("Ep.MKV"));
    assert!(is_video("a.b.mp4"));
    assert!(!is_video("legenda.srt"));
    assert!(!is_video("semextensao"));
}

#[test]
fn index_json_roundtrip() {
    let mut idx = MediaIndex {
        files: vec![vf(Area::Videos, "Ação/e1.mkv", 123), vf(Area::Arquivo, "x/y.mp4", 7)],
        scanned_at: 42,
        ..Default::default()
    };
    idx.dirs.insert(DirRef::new(Area::Videos, "Ação"));
    idx.dirs.insert(DirRef::new(Area::Arquivo, "x"));
    assert_eq!(MediaIndex::from_json(&idx.to_json()), Some(idx));
    assert_eq!(MediaIndex::from_json("lixo"), None);
}

#[test]
fn formatting_pt_br() {
    assert_eq!(fmt_count(5600), "5.600");
    assert_eq!(fmt_count(999), "999");
    assert_eq!(fmt_count(1234567), "1.234.567");
    assert_eq!(human_size(3 * 1024 * 1024 * 1024 / 2), "1,5 GB");
    assert_eq!(human_size(700 * 1024 * 1024), "700 MB");
}

#[test]
fn dotenv_parsing() {
    let m = deco_core::config::parse_dotenv(
        "# comentário\nDECO_HOST=\"1.2.3.4\"\nexport DECO_SHARE=HD\n\nX = 'y'\n",
    );
    assert_eq!(m["DECO_HOST"], "1.2.3.4");
    assert_eq!(m["DECO_SHARE"], "HD");
    assert_eq!(m["X"], "y");
}
