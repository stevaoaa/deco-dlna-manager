//! Cores do app: lidas de `system-design/paleta/paleta.json` (a mesma fonte do `Palette.kt`
//! do Android), embutido no binário. Também alimenta o tema do gpui-component.

use gpui::{App, Global, Hsla, Window};
use gpui_component::{Theme, ThemeConfig, ThemeMode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::rc::Rc;

const PALETA: &str = include_str!("../../system-design/paleta/paleta.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemePref {
    #[default]
    System,
    Light,
    Dark,
}

/// Papéis do Material 3 usados no app, mais as cores de status.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct Pal {
    pub dark: bool,
    pub primary: Hsla,
    pub on_primary: Hsla,
    pub primary_container: Hsla,
    pub on_primary_container: Hsla,
    pub secondary_container: Hsla,
    pub on_secondary_container: Hsla,
    pub error: Hsla,
    pub on_error: Hsla,
    pub error_container: Hsla,
    pub on_error_container: Hsla,
    pub surface: Hsla,
    pub on_surface: Hsla,
    pub on_surface_variant: Hsla,
    pub surface_lowest: Hsla,
    pub surface_low: Hsla,
    pub surface_container: Hsla,
    pub surface_high: Hsla,
    pub surface_highest: Hsla,
    pub outline: Hsla,
    pub outline_variant: Hsla,
    pub inverse_surface: Hsla,
    pub inverse_on_surface: Hsla,
    pub scrim: Hsla,
    pub visivel: Hsla,
    pub on_visivel: Hsla,
    pub visivel_container: Hsla,
    pub on_visivel_container: Hsla,
    pub parcial: Hsla,
    pub on_parcial: Hsla,
    pub parcial_container: Hsla,
    pub on_parcial_container: Hsla,
}

impl Global for Pal {}

#[derive(Deserialize)]
struct Paleta {
    temas: HashMap<String, HashMap<String, String>>,
}

fn hex(s: &str) -> Hsla {
    let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
    gpui::rgb(v).into()
}

impl Pal {
    fn load(dark: bool) -> (Pal, HashMap<String, String>) {
        let p: Paleta = serde_json::from_str(PALETA).expect("paleta.json válido");
        let t = p.temas[if dark { "escuro" } else { "claro" }].clone();
        let c = |k: &str| hex(t.get(k).unwrap_or_else(|| panic!("paleta sem a cor {k}")));
        let pal = Pal {
            dark,
            primary: c("primary"),
            on_primary: c("onPrimary"),
            primary_container: c("primaryContainer"),
            on_primary_container: c("onPrimaryContainer"),
            secondary_container: c("secondaryContainer"),
            on_secondary_container: c("onSecondaryContainer"),
            error: c("error"),
            on_error: c("onError"),
            error_container: c("errorContainer"),
            on_error_container: c("onErrorContainer"),
            surface: c("surface"),
            on_surface: c("onSurface"),
            on_surface_variant: c("onSurfaceVariant"),
            surface_lowest: c("surfaceContainerLowest"),
            surface_low: c("surfaceContainerLow"),
            surface_container: c("surfaceContainer"),
            surface_high: c("surfaceContainerHigh"),
            surface_highest: c("surfaceContainerHighest"),
            outline: c("outline"),
            outline_variant: c("outlineVariant"),
            inverse_surface: c("inverseSurface"),
            inverse_on_surface: c("inverseOnSurface"),
            scrim: c("scrim"),
            visivel: c("visivel"),
            on_visivel: c("onVisivel"),
            visivel_container: c("visivelContainer"),
            on_visivel_container: c("onVisivelContainer"),
            parcial: c("parcial"),
            on_parcial: c("onParcial"),
            parcial_container: c("parcialContainer"),
            on_parcial_container: c("onParcialContainer"),
        };
        (pal, t)
    }

    pub fn get(cx: &App) -> Pal {
        *cx.global::<Pal>()
    }
}

/// Tema do gpui-component (botões, campos, chaves, rolagem) com as cores da paleta.
fn component_theme(dark: bool, t: &HashMap<String, String>) -> ThemeConfig {
    let c = |k: &str| t[k].clone();
    let alpha = |k: &str, a: &str| format!("{}{a}", t[k]);
    let colors = serde_json::json!({
        "background": c("surface"),
        "foreground": c("onSurface"),
        "border": c("outlineVariant"),
        "input.border": c("outline"),
        "ring": c("primary"),
        "caret": c("primary"),
        "selection.background": alpha("primary", "40"),
        "primary.background": c("primary"),
        "primary.hover.background": alpha("primary", "e6"),
        "primary.active.background": alpha("primary", "cc"),
        "primary.foreground": c("onPrimary"),
        "secondary.background": c("secondaryContainer"),
        "secondary.hover.background": alpha("secondaryContainer", "cc"),
        "secondary.active.background": alpha("secondaryContainer", "aa"),
        "secondary.foreground": c("onSecondaryContainer"),
        "danger.background": c("error"),
        "danger.hover.background": alpha("error", "e6"),
        "danger.active.background": alpha("error", "cc"),
        "danger.foreground": c("onError"),
        "success.background": c("visivel"),
        "success.foreground": c("onVisivel"),
        "warning.background": c("parcial"),
        "warning.foreground": c("onParcial"),
        "muted.background": c("surfaceContainerHigh"),
        "muted.foreground": c("onSurfaceVariant"),
        "accent.background": c("surfaceContainerHigh"),
        "accent.foreground": c("onSurface"),
        "popover.background": c("surfaceContainer"),
        "popover.foreground": c("onSurface"),
        "list.background": c("surface"),
        "list.hover.background": c("surfaceContainerHigh"),
        "list.active.background": c("secondaryContainer"),
        "list.active.border": c("primary"),
        "switch.background": c("outline"),
        "switch.thumb.background": c("surfaceContainerLowest"),
        "progress.bar.background": c("primary"),
        "scrollbar.background": alpha("surface", "00"),
        "scrollbar.thumb.background": alpha("outline", "99"),
        "scrollbar.thumb.hover.background": c("outline"),
        "link": c("primary"),
        "link.hover": c("primary"),
        "link.active": c("primary"),
        "overlay": alpha("scrim", "66"),
        "title_bar.background": c("surfaceContainer"),
        "title_bar.border": c("outlineVariant"),
        "window.border": c("outlineVariant"),
    });
    let cfg = serde_json::json!({
        "name": if dark { "Deco Escuro" } else { "Deco Claro" },
        "mode": if dark { "dark" } else { "light" },
        "radius": 8,
        "radius.lg": 12,
        "colors": colors,
    });
    serde_json::from_value(cfg).expect("tema do gpui-component válido")
}

/// Aplica o tema (claro, escuro ou o do sistema) ao app inteiro.
pub fn apply(pref: ThemePref, window: Option<&mut Window>, cx: &mut App) {
    let dark = match pref {
        ThemePref::Light => false,
        ThemePref::Dark => true,
        ThemePref::System => {
            matches!(
                window.as_ref().map(|w| w.appearance()),
                Some(gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark)
            ) || (window.is_none()
                && matches!(
                    cx.window_appearance(),
                    gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
                ))
        }
    };
    let (light_pal, light_t) = Pal::load(false);
    let (dark_pal, dark_t) = Pal::load(true);
    cx.set_global(if dark { dark_pal } else { light_pal });
    Theme::global_mut(cx).light_theme = Rc::new(component_theme(false, &light_t));
    Theme::global_mut(cx).dark_theme = Rc::new(component_theme(true, &dark_t));
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
}
