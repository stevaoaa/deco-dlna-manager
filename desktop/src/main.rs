// Sem console extra no Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};

fn main() {
    gpui_platform::application().with_assets(gpui_kit_assets::AllAssets).run(|cx: &mut App| {
        deco_desktop::init(cx);
        let bounds = Bounds::centered(None, size(px(1180.), px(780.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("Deco DLNA".into()), ..Default::default() }),
                window_min_size: Some(size(px(860.), px(560.))),
                app_id: Some("deco-dlna-manager".into()),
                ..Default::default()
            },
            |window, cx| deco_desktop::build_root(window, cx).1,
        )
        .detach();
        cx.activate(true);
    });
}
