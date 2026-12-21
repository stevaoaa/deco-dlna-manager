//! Peças visuais reaproveitadas pelas telas.

use crate::app::NEAR_LIMIT;
use crate::theme::Pal;
use deco_core::{LevelItem, fmt_count};
use gpui::{
    AnyElement, Div, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, div, px, relative,
};
use gpui_component::{h_flex, v_flex};

pub struct LimitState {
    pub color: Hsla,
    pub label: &'static str,
}

pub fn limit_state(pal: &Pal, active: usize, limit: usize) -> LimitState {
    if active > limit {
        LimitState { color: pal.error, label: "Acima do limite" }
    } else if active as f32 >= limit as f32 * NEAR_LIMIT {
        LimitState { color: pal.parcial, label: "Próximo do teto" }
    } else {
        LimitState { color: pal.visivel, label: "Dentro do limite" }
    }
}

/// Barra arredondada simples.
pub fn bar(pal: &Pal, fraction: f32, color: Hsla) -> Div {
    div()
        .h(px(8.))
        .w_full()
        .rounded_full()
        .bg(pal.surface_highest)
        .child(div().h_full().rounded_full().bg(color).w(relative(fraction.clamp(0.0, 1.0))))
}

/// Cor e texto do status de uma linha (visível / parcial / oculto).
pub fn item_status(pal: &Pal, item: &LevelItem) -> (Hsla, String) {
    if item.fully_active() {
        (pal.visivel, format!("{} vídeo(s) · Visível", fmt_count(item.total())))
    } else if item.partial() {
        (pal.parcial, format!("{}/{} visíveis · Parcial", fmt_count(item.active), fmt_count(item.total())))
    } else {
        (pal.on_surface_variant, format!("{} vídeo(s) · Oculto", fmt_count(item.total())))
    }
}

pub fn section_title(pal: &Pal, text: impl Into<SharedString>) -> Div {
    div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(pal.primary).child(text.into())
}

/// Cartão com borda leve.
pub fn card(pal: &Pal) -> Div {
    v_flex().gap_2().p_4().rounded_xl().bg(pal.surface_low).border_1().border_color(pal.outline_variant)
}

pub fn muted(pal: &Pal, text: impl Into<SharedString>) -> Div {
    div().text_sm().text_color(pal.on_surface_variant).child(text.into())
}

/// Faixa de aviso no topo do conteúdo (erro, scan, lembrete).
pub fn banner(
    bg: Hsla,
    fg: Hsla,
    title: impl Into<SharedString>,
    body: Option<String>,
    actions: Vec<AnyElement>,
) -> Div {
    h_flex()
        .gap_3()
        .px_4()
        .py_3()
        .rounded_lg()
        .bg(bg)
        .text_color(fg)
        .child(
            v_flex()
                .flex_1()
                .gap_0p5()
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title.into()))
                .children(body.map(|b| div().text_sm().child(b))),
        )
        .children(actions)
}

/// Rótulo pequeno colorido (Visível, Parcial…).
pub fn pill(bg: Hsla, fg: Hsla, text: impl Into<SharedString>) -> impl IntoElement {
    div().px_2().py_0p5().rounded_full().bg(bg).text_color(fg).text_xs().child(text.into())
}

pub fn fmt_date(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .map(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%d/%m %H:%M").to_string())
        .unwrap_or_default()
}
