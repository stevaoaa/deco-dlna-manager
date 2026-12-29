//! Prints das telas sem abrir janela: renderiza o app headless (wgpu) contra um servidor
//! SMB e salva PNGs. Use SEMPRE a biblioteca fictícia de `docs/demo/` (os prints movem
//! pastas de verdade nela), nunca o Deco real.
//!
//! ```sh
//! python3 docs/demo/gerar_demo.py /tmp/deco-demo && chmod -R a+rwX /tmp/deco-demo
//! docker run -d --rm --name deco-demo-smb -p 4445:445 -v /tmp/deco-demo:/share deco-demo-smb
//! cargo run -p deco-desktop --features prints --bin prints -- docs/screenshots/desktop 127.0.0.1:4445 HD
//! ```

use deco_desktop::app::{AppView, Page};
use deco_desktop::theme::ThemePref;
use gpui::{AnyWindowHandle, Entity, HeadlessAppContext, Window, px, size};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

struct Shot {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    view: Entity<AppView>,
    out: PathBuf,
}

impl Shot {
    fn act(&mut self, f: impl FnOnce(&mut AppView, &mut Window, &mut gpui::Context<AppView>)) {
        let view = self.view.clone();
        self.cx
            .update_window(self.window, |_, window, app| view.update(app, |v, cx| f(v, window, cx)))
            .unwrap();
        self.settle();
    }

    fn read<R>(&mut self, f: impl FnOnce(&AppView, &gpui::App) -> R) -> R {
        let view = self.view.clone();
        self.cx.update(|app| f(view.read(app), app))
    }

    /// Deixa as tarefas (inclusive o SMB em segundo plano) terminarem e redesenha.
    fn settle(&mut self) {
        for _ in 0..50 {
            self.cx.run_until_parked();
            let busy = self.read(|v, _| v.busy() || v.subs_busy());
            if !busy {
                break;
            }
            self.cx.advance_clock(std::time::Duration::from_millis(200));
        }
        self.cx.update_window(self.window, |_, window, _| window.refresh()).unwrap();
        self.cx.run_until_parked();
    }

    fn save(&mut self, name: &str) {
        self.settle();
        let img = self.cx.capture_screenshot(self.window).expect("captura");
        let path = self.out.join(format!("{name}.png"));
        img.save(&path).expect("salvar png");
        println!("  {}", path.display());
    }
}

fn sparse(path: &std::path::Path, size: u64) {
    std::fs::File::create(path).unwrap().set_len(size).unwrap();
}

/// MKV só com legendas: (idioma, nome, padrão, texto).
fn subs_mkv(path: &std::path::Path, tracks: &[(&str, &str, bool, &str)]) {
    let mut cmd = std::process::Command::new("mkvmerge");
    cmd.arg("-q").arg("-o").arg(path);
    let mut tmp = Vec::new();
    for (n, (lang, name, default, text)) in tracks.iter().enumerate() {
        let srt = path.with_extension(format!("{n}.srt"));
        let cues: String = text
            .split(". ")
            .enumerate()
            .map(|(i, l)| format!("{}\n00:00:{i:02},000 --> 00:00:{i:02},900\n{l}\n\n", i + 1))
            .collect();
        std::fs::write(&srt, cues).unwrap();
        cmd.args(["--language", &format!("0:{lang}"), "--track-name", &format!("0:{name}")]);
        cmd.args(["--default-track-flag", &format!("0:{}", if *default { "yes" } else { "no" })]).arg(&srt);
        tmp.push(srt);
    }
    assert!(cmd.status().expect("mkvmerge").success());
    for t in tmp {
        std::fs::remove_file(t).unwrap();
    }
}

/// Série fictícia com as situações que o "Ajustar legendas" trata.
fn subs_demo(dir: &std::path::Path) {
    const BR: &str = "Você não sabe o que está fazendo aqui. Eu não vou deixar você sair com ele. A gente tem \
        que ir embora agora, mas ela não quer. Vocês são muito teimosos. Isso não é um problema meu. Quem foi \
        que fez isso com a sua casa? Eu estou falando sério, então vai logo";
    const BR2: &str = "Cê nem faz ideia do que anda aprontando, né. Você fica, ela vai embora. Está ficando \
        tarde e vocês continuam discutindo com ela. Que gente cabeça-dura. O problema é seu, não meu. Quem \
        destruiu a sua sala, então? Está achando que é brincadeira";
    const PT: &str = "Tu não sabes o que estás a fazer aqui. Eu não vou deixar que saias com ele. Tens de ir \
        embora agora, mas ela não quer. És muito teimoso, de facto. Isso não é um problema meu. Quem foi que \
        fez isso com a tua casa? Eu estou a falar a sério, então vai";
    const EN: &str = "You do not know what you are doing here. I will not let you leave with him. We have to go \
        now, but she does not want to. You are all so stubborn. That is not my problem. Who was it that did \
        this to your house? I am being serious, so go";
    let ep = |n: u32| dir.join(format!("Estrela do Norte - {n:02}.mkv"));
    let en = ("eng", "English (Full)", true, EN);
    for n in [1, 2, 3] {
        subs_mkv(&ep(n), &[en, ("por", "", false, BR)]);
    }
    subs_mkv(&ep(4), &[en, ("und", "", false, BR)]);
    subs_mkv(&ep(5), &[("por", "", true, BR), en]);
    subs_mkv(&ep(6), &[en, ("por", "Opção 1", false, BR), ("por", "Opção 2", false, BR2)]);
    subs_mkv(&ep(7), &[en, ("por", "", false, PT)]);
    subs_mkv(&ep(8), &[en]);
    for n in 9..=12 {
        subs_mkv(&ep(n), &[("eng", "English (Full)", false, EN), ("por", "Português (Brasil)", true, BR)]);
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "prints".into()));
    let host = args.next().unwrap_or_else(|| "127.0.0.1:4445".into());
    let share = args.next().unwrap_or_else(|| "HD".into());
    std::fs::create_dir_all(&out).unwrap();

    // Configuração isolada: nada do usuário é lido nem gravado.
    let tmp = std::env::temp_dir().join(format!("deco-prints-{}", std::process::id()));
    let cfg_dir = tmp.join("config");
    std::fs::create_dir_all(&cfg_dir).unwrap();

    // Downloads falsos (arquivos esparsos): uma série nova, um filme e uma série que já está no HD.
    let dl = tmp.join("Downloads");
    let serie = dl.join("Nova Série (2025) [1080p]");
    std::fs::create_dir_all(serie.join("Temporada 01")).unwrap();
    for i in 1..=4 {
        sparse(&serie.join("Temporada 01").join(format!("Ep {i:02}.mkv")), 24 << 20);
    }
    std::fs::write(serie.join("Temporada 01").join("Ep 01.srt"), "1\n00:00:01,000 --> 00:00:02,000\nOi\n")
        .unwrap();
    sparse(&dl.join("Curta Metragem.mp4"), 40 << 20);
    // Episódios de séries que já estão no HD: o destino é sugerido pelo nome.
    sparse(&dl.join("Frieren.S02E13.1080p.WEB-DL.x265.mkv"), 20 << 20);
    sparse(&dl.join("[SubsPlease] Naruto Shippuden - 501 (1080p).mkv"), 20 << 20);
    // Legendas para ajustar (precisa do MKVToolNix).
    let subs = deco_core::mkv::available().then(|| dl.join("Estrela do Norte [1080p]"));
    if let Some(dir) = &subs {
        std::fs::create_dir_all(dir).unwrap();
        subs_demo(dir);
    }
    std::fs::create_dir_all(dl.join("Breaking Bad")).unwrap();
    sparse(&dl.join("Breaking Bad").join("S05E16.mkv"), 30 << 20);
    std::fs::create_dir_all(dl.join("Sem vídeos")).unwrap();
    std::fs::write(dl.join("Sem vídeos").join("leia-me.txt"), "x").unwrap();
    std::fs::write(
        cfg_dir.join("config.json"),
        serde_json::json!({ "host": host, "share": share, "user": "", "max_videos": 5600, "theme": "Dark", "watch_dir": dl })
            .to_string(),
    )
    .unwrap();
    // SAFETY: ainda não há outras threads.
    unsafe {
        std::env::set_var("DECO_DESKTOP_CONFIG_DIR", &cfg_dir);
        std::env::set_var("DECO_DESKTOP_CACHE_DIR", tmp.join("cache"));
        std::env::set_var("DECO_DESKTOP_NO_KEYRING", "1");
    }

    let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("Noto Sans"));
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(gpui_kit_assets::AllAssets), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(deco_desktop::init);
    let view_slot: Rc<RefCell<Option<Entity<AppView>>>> = Rc::default();
    let slot = view_slot.clone();
    let handle = cx
        .open_window(size(px(1180.), px(760.)), move |window, app| {
            let (view, root) = deco_desktop::build_root(window, app);
            *slot.borrow_mut() = Some(view);
            root
        })
        .expect("abrir janela headless");
    let window: AnyWindowHandle = handle.into();
    cx.simulate_window_scale_factor_change(window, 2.0);
    let view = view_slot.borrow().clone().unwrap();
    let mut s = Shot { cx, window, view, out };

    s.settle();
    let (videos, err) =
        s.read(|v, _| (v.index.as_ref().map(|i| i.files.len()), v.error.as_ref().map(|e| e.message.clone())));
    println!("biblioteca: {videos:?} vídeos, erro: {err:?}");

    s.save("01-biblioteca");

    s.act(|v, w, cx| v.navigate_into("One Piece", w, cx));
    s.save("02-pasta");

    // Mostrar vários ocultos de uma vez: passa do limite → confirmação extra.
    s.act(|v, w, cx| {
        v.navigate_to(0, w, cx);
        let hidden: Vec<String> =
            v.visible_items(cx).into_iter().filter(|i| i.active == 0).map(|i| i.name).collect();
        v.select_all(hidden, cx);
    });
    s.save("03-selecao");
    s.act(|v, _, cx| v.request_move_selected(true, cx));
    s.save("04-limite");
    s.act(|v, _, cx| {
        v.dismiss_sheet(cx);
        v.clear_selection(cx);
    });

    // Ação real na biblioteca fictícia: mostrar um arco de One Piece.
    s.act(|v, w, cx| {
        v.navigate_into("One Piece", w, cx);
        let item = v.visible_items(cx).into_iter().find(|i| i.name == "03 Skypiea").unwrap();
        v.request_move(vec![item], true, cx);
    });
    s.save("05-confirmar");
    s.act(|v, _, cx| v.confirm(cx));
    s.save("06-execucao");
    s.act(|v, w, cx| {
        v.dismiss_sheet(cx);
        v.navigate_to(0, w, cx);
        v.navigate_into("Naruto Shippuden", w, cx);
        v.open_loose(cx);
    });
    s.save("07-arquivos-soltos");
    s.act(|v, w, cx| {
        v.close_loose(cx);
        v.navigate_to(0, w, cx);
        v.set_page(Page::Maintenance, cx);
    });
    s.save("08-manutencao");
    s.act(|v, _, cx| v.request_fix_names(cx));
    s.save("09-corrigir-nomes");
    s.act(|v, w, cx| {
        v.dismiss_sheet(cx);
        v.set_theme(ThemePref::Light, w, cx);
        v.set_page(Page::Library, cx);
    });
    s.save("10-tema-claro");
    s.act(|v, _, cx| v.set_page(Page::Settings, cx));
    s.save("11-configuracoes");

    s.act(|v, w, cx| {
        v.set_theme(ThemePref::Dark, w, cx);
        v.navigate_to(0, w, cx);
        v.upload_here(cx);
        v.toggle_dest_browser(cx);
    });
    s.save("12-enviar-destino");
    s.act(|v, _, cx| v.toggle_dest_browser(cx));
    s.save("13-enviar-downloads");
    if let Some(dir) = subs {
        s.act(|v, _, cx| v.open_subs(dir, cx));
        s.save("16-legendas-previa");
        s.act(|v, _, cx| v.toggle_subs_tracks(5, cx));
        s.save("17-legendas-escolher");
        s.act(|v, w, cx| {
            v.choose_sub(5, Some(1), cx);
            v.set_theme(ThemePref::Light, w, cx);
        });
        s.save("18-legendas-previa-claro");
        s.act(|v, w, cx| {
            v.set_theme(ThemePref::Dark, w, cx);
            v.apply_subs(cx);
        });
        s.save("19-legendas-resultado");
        s.act(|v, _, cx| v.close_subs(cx));
    } else {
        println!("sem MKVToolNix: prints de legendas pulados");
    }
    s.act(|v, _, cx| v.add_new_from_pc(cx));
    s.save("14-enviar-fila");
    s.act(|v, _, cx| v.start_uploads(cx));
    for _ in 0..600 {
        if !s.read(|v, _| v.up.running) {
            break;
        }
        s.cx.advance_clock(std::time::Duration::from_millis(500));
        s.cx.run_until_parked();
    }
    let states =
        s.read(|v, _| v.up.items.iter().map(|i| format!("{}: {:?}", i.name, i.state)).collect::<Vec<_>>());
    println!("envio: {states:?}");
    s.save("15-envio-concluido");

    let _ = std::fs::remove_dir_all(&tmp);
}
