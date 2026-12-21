//! Cenários do repo numa pasta temporária (LocalFs).

mod common;

use common::*;
use deco_core::*;
use tempfile::TempDir;

fn lib() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    build_library(&LocalFs::new(dir.path()));
    dir
}

macro_rules! local {
    ($($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            let dir = lib();
            let root = dir.path().to_path_buf();
            common::$name(&move || Box::new(LocalFs::new(root.clone())));
        }
    )*};
}

local!(
    scan_prunes_and_indexes,
    move_flow,
    move_loose_files,
    move_failure_reports_reason,
    fix_and_undo_names,
    reset_everything,
    upload_folder_and_file,
    upload_resumes_partial,
);

#[test]
fn rename_never_overwrites() {
    let dir = lib();
    let fs = LocalFs::new(dir.path());
    assert_eq!(fs.rename(r"Videos\solto.mp4", r".Arquivo\raiz-solta.mkv"), Err(FsError::Collision));
    assert_eq!(fs.rename(r"Videos\nada.mkv", r"Videos\x.mkv"), Err(FsError::NotFound));
    // Pasta sobre pasta vazia também não (no Unix o rename substituiria).
    fs.mkdir(r"Videos\vazia").unwrap();
    assert_eq!(fs.rename(r"Videos\Serie Ativa", r"Videos\vazia"), Err(FsError::Collision));
}

#[test]
fn index_cache_roundtrip() {
    let dir = lib();
    let data = tempfile::tempdir().unwrap();
    let mut r = DecoRepo::new(Box::new(LocalFs::new(dir.path())), "host/HD", Some(data.path().into()));
    let scanned = r.full_scan(&|| false, &mut |_| {}).unwrap().clone();
    let mut again = DecoRepo::new(Box::new(LocalFs::new(dir.path())), "host/HD", Some(data.path().into()));
    assert_eq!(again.load_cache(), Some(&scanned));
    let mut other = DecoRepo::new(Box::new(LocalFs::new(dir.path())), "outro/HD", Some(data.path().into()));
    assert_eq!(other.load_cache(), None, "cada servidor tem o seu cache");
}

#[test]
fn scan_can_be_cancelled() {
    let dir = lib();
    let mut r = DecoRepo::new(Box::new(LocalFs::new(dir.path())), "t", None);
    assert_eq!(r.full_scan(&|| true, &mut |_| {}).unwrap_err(), FsError::Cancelled);
    assert!(r.index().is_none());
}

#[test]
fn scan_requires_known_folders() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = DecoRepo::new(Box::new(LocalFs::new(dir.path())), "t", None);
    assert!(matches!(r.full_scan(&|| false, &mut |_| {}), Err(FsError::Other(_))));
}
