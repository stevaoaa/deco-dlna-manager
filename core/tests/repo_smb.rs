//! Os mesmos cenários do repo, via SMB, contra um Samba de teste **vazio**.
//!
//! ```sh
//! mkdir -p /tmp/deco-smb-test && chmod a+rwX /tmp/deco-smb-test
//! docker build -t deco-demo-smb docs/demo
//! docker run -d --rm --name deco-smb-test -p 4445:445 -v /tmp/deco-smb-test:/share deco-demo-smb
//! DECO_SMB_TEST=127.0.0.1:4445/HD cargo test -p deco-core --test repo_smb -- --ignored --test-threads=1
//! ```
//!
//! Cada teste cria a biblioteca falsa na raiz do compartilhamento e apaga tudo no fim.
//! Recusa rodar se já houver `Videos/` ou `.Arquivo/` lá: nunca aponte para o Deco real.
#![cfg(feature = "smb")]

mod common;

use deco_core::*;

fn cfg() -> ServerConfig {
    let spec = std::env::var("DECO_SMB_TEST").expect("defina DECO_SMB_TEST=host:porta/share");
    let (addr, share) = spec.split_once('/').expect("formato host:porta/share");
    let (host, port) = match addr.split_once(':') {
        Some((h, p)) => (h, Some(p.parse().unwrap())),
        None => (addr, None),
    };
    ServerConfig { host: host.into(), share: share.into(), port, ..Default::default() }
}

fn remove_tree(fs: &dyn Fs, path: &str) {
    if let Ok(entries) = fs.list(path) {
        for e in entries {
            let p = join_share(path, &e.name);
            if e.is_dir {
                remove_tree(fs, &p)
            } else {
                let _ = fs.remove_file(&p);
            }
        }
    }
    let _ = fs.remove_dir(path);
}

fn with_share(scenario: fn(common::Factory)) {
    let cfg = cfg();
    let fs = SmbFs::new(cfg.clone());
    for root in [Area::Videos.root(), Area::Arquivo.root(), RENAME_MAP_FILE] {
        assert!(!fs.exists(root).unwrap(), "o compartilhamento de teste não está vazio ({root}): abortando");
    }
    common::build_library(&fs);
    let result = std::panic::catch_unwind(|| scenario(&|| Box::new(SmbFs::new(cfg.clone()))));
    remove_tree(&fs, Area::Videos.root());
    remove_tree(&fs, Area::Arquivo.root());
    let _ = fs.remove_file(RENAME_MAP_FILE);
    if let Err(p) = result {
        std::panic::resume_unwind(p);
    }
}

macro_rules! smb {
    ($($name:ident),* $(,)?) => {$(
        #[test]
        #[ignore = "precisa de um Samba de teste: veja o topo do arquivo"]
        fn $name() {
            with_share(common::$name);
        }
    )*};
}

smb!(
    scan_prunes_and_indexes,
    move_flow,
    move_loose_files,
    move_failure_reports_reason,
    fix_and_undo_names,
    reset_everything,
    upload_folder_and_file,
    upload_resumes_partial,
);
