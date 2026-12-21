//! Cenários do repo que rodam sobre qualquer [`Fs`]: numa pasta temporária (sempre) e
//! num Samba de teste (ver `tests/smb.rs`). Usam só uma biblioteca falsa criada aqui.

#![allow(dead_code)]

use deco_core::*;
use std::collections::BTreeSet;

/// Cria uma conexão nova com o mesmo compartilhamento.
pub type Factory<'a> = &'a dyn Fn() -> Box<dyn Fs>;

fn put(fs: &dyn Fs, path: &str) {
    fs.mkdirs(parent_share(path)).unwrap();
    fs.write_all(path, b"clip").unwrap();
}

/// Biblioteca falsa, com os casos que importam: pastas parciais, nomes problemáticos
/// aninhados, vídeos soltos, pastas vazias ou só com ocultos (somem no scan).
pub fn build_library(fs: &dyn Fs) {
    for p in [
        r"Videos\Filme (2020)\filme.mkv",
        r"Videos\Serie Ativa\S01\e1.mkv",
        r"Videos\Serie Ativa\S01\e2.mkv",
        r"Videos\Serie Ativa\S01\.oculto.mkv",
        r"Videos\Serie Ativa\.extras\bonus.mkv",
        r"Videos\Serie Ativa\S01\legenda.srt",
        r"Videos\solto.mp4",
        r".Arquivo\zz-teste\S01\ep1.mkv",
        r".Arquivo\zz-teste\S01\ep2.mkv",
        r".Arquivo\zz-teste\S02\ep3.mkv",
        r".Arquivo\[Anime] Show!\S01 (Dub)\a1.mkv",
        r".Arquivo\vazia\.DS_Store",
        r".Arquivo\raiz-solta.mkv",
    ] {
        put(fs, p);
    }
    fs.mkdirs(r".Arquivo\vazia2\sub").unwrap();
}

pub fn repo(make: Factory) -> DecoRepo {
    let mut r = DecoRepo::new(make(), "teste", None);
    r.full_scan(&|| false, &mut |_| {}).unwrap();
    r
}

pub fn item(r: &DecoRepo, path: &str, name: &str) -> LevelItem {
    r.index()
        .unwrap()
        .level(path)
        .into_iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("{name} não está em [{path}]"))
}

type Snapshot = (BTreeSet<(Area, String)>, BTreeSet<DirRef>);

pub fn snapshot(idx: &MediaIndex) -> Snapshot {
    (idx.files.iter().map(|f| (f.area, f.rel.clone())).collect(), idx.dirs.iter().cloned().collect())
}

/// O índice mantido incrementalmente tem que ser igual a um scan do zero.
pub fn assert_matches_fresh_scan(r: &DecoRepo, make: Factory) {
    let inc = snapshot(r.index().unwrap());
    let fresh = repo(make);
    let fresh = snapshot(fresh.index().unwrap());
    assert_eq!(inc.0, fresh.0, "vídeos do índice incremental ≠ scan completo");
    assert_eq!(inc.1, fresh.1, "pastas do índice incremental ≠ scan completo");
}

// ── Cenários ───────────────────────────────────────────────────

pub fn scan_prunes_and_indexes(make: Factory) {
    let r = repo(make);
    let fs = make();
    let idx = r.index().unwrap();
    // filme, e1, e2, solto: o Deco não vê .oculto.mkv nem o que está em .extras/
    assert_eq!(idx.count(Area::Videos), 4);
    assert_eq!(item(&r, "", "Serie Ativa").total(), 2);
    assert!(fs.exists(r"Videos\Serie Ativa\.extras\bonus.mkv").unwrap(), "pasta oculta com vídeo fica");
    assert_eq!(idx.count(Area::Arquivo), 5);
    assert!(!fs.exists(r".Arquivo\vazia").unwrap(), "pasta só com oculto devia sumir");
    assert!(!fs.exists(r".Arquivo\vazia2").unwrap(), "pasta vazia aninhada devia sumir");
    assert!(!idx.dirs.contains(&DirRef::new(Area::Arquivo, "vazia")));
    let names: Vec<_> = idx.level("").into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["[Anime] Show!", "Filme (2020)", "Serie Ativa", "zz-teste", LOOSE_NAME]);
    let loose = item(&r, "", LOOSE_NAME);
    assert_eq!((loose.active, loose.inactive), (1, 1));
}

/// O mesmo fluxo do `DecoRepoIntegrationTest.fullFlowOnDummySeries`.
pub fn move_flow(make: Factory) {
    const T: &str = "zz-teste";
    let mut r = repo(make);
    let fs = make();
    let before = r.index().unwrap().count(Area::Videos);
    let t = item(&r, "", T);
    assert_eq!((t.active, t.inactive), (0, 3));

    // A) mostra só S01 → parcial
    r.move_item(T, &item(&r, T, "S01"), true).unwrap();
    let t = item(&r, "", T);
    assert!(t.partial());
    assert_eq!(t.active, 2);
    assert_eq!(r.index().unwrap().count(Area::Videos), before + 2);

    // B) mostra a série inteira → o destino já existe → mescla
    r.move_item("", &t, true).unwrap();
    let t = item(&r, "", T);
    assert!(t.fully_active());
    assert_eq!(t.active, 3);
    assert!(!fs.exists(&smb_path(Area::Arquivo, T)).unwrap(), "sobrou em .Arquivo");

    // C) oculta → volta para .Arquivo
    r.move_item("", &item(&r, "", T), false).unwrap();
    let t = item(&r, "", T);
    assert_eq!((t.active, t.inactive), (0, 3));
    assert!(!fs.exists(&smb_path(Area::Videos, T)).unwrap());
    assert_eq!(r.index().unwrap().count(Area::Videos), before);

    assert_matches_fresh_scan(&r, make);
}

pub fn move_loose_files(make: Factory) {
    let mut r = repo(make);
    let fs = make();
    // Oculta os soltos de S01: Videos/Serie Ativa/S01 fica só com ocultos e a legenda.
    let loose = item(&r, "Serie Ativa/S01", LOOSE_NAME);
    assert_eq!(loose.active, 2);
    r.move_item("Serie Ativa/S01", &loose, false).unwrap();
    assert!(fs.exists(r".Arquivo\Serie Ativa\S01\e1.mkv").unwrap());
    assert!(fs.exists(r"Videos\Serie Ativa\S01\legenda.srt").unwrap(), "só vídeos se movem");
    let s = item(&r, "", "Serie Ativa");
    // O .oculto.mkv que ficou em Videos/ não conta: a série inteira está oculta.
    assert_eq!((s.active, s.inactive), (0, 2));
    assert_matches_fresh_scan(&r, make);

    // Soltos da raiz: Videos/solto.mp4 → .Arquivo/solto.mp4
    r.move_item("", &item(&r, "", LOOSE_NAME), false).unwrap();
    assert!(fs.exists(r".Arquivo\solto.mp4").unwrap());
    assert_matches_fresh_scan(&r, make);
}

pub fn move_failure_reports_reason(make: Factory) {
    let mut r = repo(make);
    let fs = make();
    // Some da rede antes de mover: o motivo vem preenchido e nada quebra.
    let s = item(&r, "", "zz-teste");
    fs.rename(r".Arquivo\zz-teste", r".Arquivo\zz-outro").unwrap();
    let err = r.move_item("", &s, true).unwrap_err();
    assert!(err.0.contains("não encontrada"), "{err}");
    fs.rename(r".Arquivo\zz-outro", r".Arquivo\zz-teste").unwrap();
}

/// Mapa escrito pelo script de PC, com acento: tem que continuar igual depois.
pub const SCRIPT_MAP: &str = "{\n  \"/mnt/deco/Videos/Ação\": \"/mnt/deco/Videos/Ação!\"\n}";

pub fn fix_and_undo_names(make: Factory) {
    let fs = make();
    fs.write_all(RENAME_MAP_FILE, SCRIPT_MAP.as_bytes()).unwrap();
    let mut r = repo(make);

    let plan = r.plan_fix().unwrap();
    let pairs: Vec<_> = plan.iter().map(|p| (p.old_path.as_str(), p.new_path.as_str())).collect();
    // Mais fundas primeiro.
    assert_eq!(
        pairs,
        [
            (r".Arquivo\[Anime] Show!\S01 (Dub)", r".Arquivo\[Anime] Show!\S01 Dub"),
            (r"Videos\Filme (2020)", r"Videos\Filme 2020"),
            (r".Arquivo\[Anime] Show!", r".Arquivo\Anime Show"),
        ]
    );
    for p in &plan {
        r.fix_one(p).unwrap();
    }
    assert!(fs.exists(r".Arquivo\Anime Show\S01 Dub\a1.mkv").unwrap());
    let names: Vec<_> = r.index().unwrap().level("").into_iter().map(|i| i.name).collect();
    assert!(
        names.contains(&"Anime Show".to_string()) && names.contains(&"Filme 2020".to_string()),
        "{names:?}"
    );
    assert_matches_fresh_scan(&r, make);

    // Formato do script: indent 2, acento sem escape, entrada antiga preservada no início.
    let txt = fs.read_text(RENAME_MAP_FILE).unwrap().unwrap();
    assert_eq!(
        txt,
        "{\n  \"/mnt/deco/Videos/Ação\": \"/mnt/deco/Videos/Ação!\",\n  \
         \"/mnt/deco/.Arquivo/[Anime] Show!/S01 Dub\": \"/mnt/deco/.Arquivo/[Anime] Show!/S01 (Dub)\",\n  \
         \"/mnt/deco/Videos/Filme 2020\": \"/mnt/deco/Videos/Filme (2020)\",\n  \
         \"/mnt/deco/.Arquivo/Anime Show\": \"/mnt/deco/.Arquivo/[Anime] Show!\"\n}"
    );

    // Desfazer: mais rasas primeiro; a filha só existe depois que a mãe volta.
    let undo = r.plan_unfix().unwrap();
    let order: Vec<_> = undo.iter().map(|e| (e.new_path.as_str(), e.exists)).collect();
    assert_eq!(
        order,
        [
            (r"Videos\Ação", false),
            (r"Videos\Filme 2020", true),
            (r".Arquivo\Anime Show", true),
            (r".Arquivo\[Anime] Show!\S01 Dub", false),
        ]
    );
    let results: Vec<_> = undo.iter().map(|e| r.unfix_one(e)).collect();
    assert_eq!(results[0], Err(ItemError("Pasta não existe mais".into())), "entrada antiga do script");
    assert!(results[1..].iter().all(|x| x.is_ok()), "{results:?}");
    assert!(fs.exists(r".Arquivo\[Anime] Show!\S01 (Dub)\a1.mkv").unwrap());
    assert!(fs.exists(r"Videos\Filme (2020)\filme.mkv").unwrap());
    assert_eq!(fs.read_text(RENAME_MAP_FILE).unwrap().unwrap(), SCRIPT_MAP);
    assert_matches_fresh_scan(&r, make);

    r.clear_rename_map().unwrap();
    assert_eq!(fs.read_text(RENAME_MAP_FILE).unwrap().unwrap(), "{}");
}

pub fn reset_everything(make: Factory) {
    let mut r = repo(make);
    let fs = make();
    // Parte da série em cada lado, para o reset precisar mesclar.
    r.move_item("zz-teste", &item(&r, "zz-teste", "S01"), true).unwrap();
    let entries = r.reset_entries().unwrap();
    assert_eq!(entries, ["[Anime] Show!", "zz-teste", LOOSE_NAME]);
    for e in &entries {
        r.reset_one(e).unwrap();
    }
    let idx = r.full_scan(&|| false, &mut |_| {}).unwrap();
    assert_eq!(idx.count(Area::Arquivo), 0);
    assert_eq!(idx.count(Area::Videos), 9); // os 4 de Videos/ + os 5 de .Arquivo/
    assert!(fs.exists(r"Videos\raiz-solta.mkv").unwrap());
    assert!(fs.exists(r"Videos\zz-teste\S02\ep3.mkv").unwrap());
    assert!(!fs.exists(r".Arquivo\zz-teste").unwrap());
}

// ── Envio ──────────────────────────────────────────────────────

/// Uma pasta de downloads no PC: série com nome problemático, legenda e lixo de download.
fn downloads() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let s = d.path().join("Nova Serie (2024) [1080p]");
    std::fs::create_dir_all(s.join("S01 (Dub)")).unwrap();
    // Maior que um bloco, para passar por várias gravações.
    let big: Vec<u8> = (0..(2 * 1024 * 1024 + 123)).map(|i| (i % 251) as u8).collect();
    std::fs::write(s.join("S01 (Dub)").join("e1.mkv"), &big).unwrap();
    std::fs::write(s.join("S01 (Dub)").join("e1.srt"), b"legenda").unwrap();
    std::fs::write(s.join("S01 (Dub)").join("e2.mkv.part"), b"incompleto").unwrap();
    std::fs::write(s.join(".nfo-oculto"), b"x").unwrap();
    std::fs::write(d.path().join("Filme Solto.mp4"), b"filme").unwrap();
    d
}

fn send_all(fs: &dyn Fs, p: &upload::UploadPlan) -> Vec<upload::Sent> {
    p.files.iter().map(|f| upload::send_file(fs, p.area, f, &|| false, &mut |_| {}).unwrap()).collect()
}

pub fn upload_folder_and_file(make: Factory) {
    let dl = downloads();
    let mut r = repo(make);
    let fs = make();
    let before = r.index().unwrap().count(Area::Videos);

    let p = upload::plan(&dl.path().join("Nova Serie (2024) [1080p]"), Area::Videos, "", true).unwrap();
    assert_eq!(p.rel, "Nova Serie 2024 1080p");
    assert_eq!(
        p.files.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(),
        ["Nova Serie 2024 1080p/S01 Dub/e1.mkv", "Nova Serie 2024 1080p/S01 Dub/e1.srt"]
    );
    assert_eq!((p.videos, p.skipped, p.renamed.len()), (1, 2, 2));
    assert_eq!(send_all(fs.as_ref(), &p), [upload::Sent::Uploaded; 2]);
    let sent = fs.read(r"Videos\Nova Serie 2024 1080p\S01 Dub\e1.mkv").unwrap();
    assert_eq!(sent, std::fs::read(&p.files[0].src).unwrap());
    assert!(!fs.exists(r"Videos\Nova Serie 2024 1080p\S01 Dub\e1.mkv.parcial").unwrap());
    r.refresh_uploaded(p.area, &p.rel, p.is_dir).unwrap();

    // Arquivo solto dentro de uma série que só existe oculta: a pasta passa a existir nas duas áreas.
    let f = upload::plan(&dl.path().join("Filme Solto.mp4"), Area::Videos, "zz-teste/S01", false).unwrap();
    assert_eq!(send_all(fs.as_ref(), &f), [upload::Sent::Uploaded]);
    r.refresh_uploaded(f.area, &f.rel, f.is_dir).unwrap();

    assert_eq!(r.index().unwrap().count(Area::Videos), before + 2);
    let zz = item(&r, "", "zz-teste");
    assert!(zz.partial(), "zz-teste deveria ficar parcial: {zz:?}");
    assert_matches_fresh_scan(&r, make);

    // Mandar de novo: já está lá.
    assert_eq!(send_all(fs.as_ref(), &p), [upload::Sent::AlreadyThere; 2]);
}

pub fn upload_resumes_partial(make: Factory) {
    let dl = downloads();
    let fs = make();
    let p = upload::plan(&dl.path().join("Nova Serie (2024) [1080p]"), Area::Arquivo, "", true).unwrap();
    let f = &p.files[0];
    let data = std::fs::read(&f.src).unwrap();

    // Para no meio (depois do primeiro bloco).
    let stop = std::cell::Cell::new(false);
    let res = upload::send_file(fs.as_ref(), p.area, f, &|| stop.get(), &mut |n| {
        if n > 0 {
            stop.set(true)
        }
    });
    assert_eq!(res, Err(FsError::Cancelled));
    let partial = r".Arquivo\Nova Serie 2024 1080p\S01 Dub\e1.mkv.parcial";
    let had = fs.entry(partial).unwrap().unwrap().size;
    assert!(had > 0 && had < f.size, "parcial com {had} bytes");
    assert!(!fs.exists(r".Arquivo\Nova Serie 2024 1080p\S01 Dub\e1.mkv").unwrap());
    assert_eq!(upload::already_sent(fs.as_ref(), p.area, f).unwrap(), had);

    // Continua de onde parou.
    let mut first = None;
    let res = upload::send_file(fs.as_ref(), p.area, f, &|| false, &mut |n| {
        first.get_or_insert(n);
    });
    assert_eq!(res, Ok(upload::Sent::Uploaded));
    assert_eq!(first, Some(had));
    assert_eq!(fs.read(r".Arquivo\Nova Serie 2024 1080p\S01 Dub\e1.mkv").unwrap(), data);
    assert!(!fs.exists(partial).unwrap());

    // Nome igual com conteúdo diferente: não sobrescreve.
    std::fs::write(&f.src, b"outro").unwrap();
    let p2 = upload::plan(&dl.path().join("Nova Serie (2024) [1080p]"), Area::Arquivo, "", true).unwrap();
    assert_eq!(
        upload::send_file(fs.as_ref(), p2.area, &p2.files[0], &|| false, &mut |_| {}),
        Err(FsError::Collision)
    );
}
