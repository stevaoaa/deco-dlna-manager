#![recursion_limit = "512"]

//! Deco DLNA Manager para desktop: controla o que o servidor DLNA do Deco indexa,
//! movendo pastas entre `Videos/` e `.Arquivo/` no HD USB via SMB.

pub mod app;
pub mod settings;
pub mod subs;
pub mod theme;
pub mod ui;
pub mod uploads;

use gpui::{App, AppContext, Entity, Window};
use gpui_component::Root;

/// Prepara o app (componentes e tema) antes de abrir a janela.
pub fn init(cx: &mut App) {
    gpui_component::init(cx);
    theme::apply(settings::Settings::load().theme, None, cx);
}

/// Conteúdo da janela principal.
pub fn build_root(window: &mut Window, cx: &mut App) -> (Entity<app::AppView>, Entity<Root>) {
    let pref = settings::Settings::load().theme;
    // Segue o tema do sistema quando a preferência é "Sistema".
    window
        .observe_window_appearance(|window, cx| {
            let pref = settings::Settings::load().theme;
            if pref == theme::ThemePref::System {
                theme::apply(pref, Some(window), cx);
            }
        })
        .detach();
    theme::apply(pref, Some(window), cx);
    let view = cx.new(|cx| app::AppView::new(window, cx));
    let root = cx.new(|cx| Root::new(view.clone(), window, cx));
    (view, root)
}
