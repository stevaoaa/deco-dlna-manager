//! Janela principal: barra lateral, a página escolhida e as camadas por cima
//! (confirmação/execução, legendas, arquivos soltos, aviso curto).

mod library;
mod loose;
mod maintenance;
mod settings_page;
mod sheet;
mod subs;
mod uploads;
pub mod widgets;

use crate::app::{AppView, Page};
use crate::theme::Pal;
use deco_core::{Area, fmt_count};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::Button;
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex, v_flex};
use gpui_kit_assets::IconName as Lucide;
use widgets::*;

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Pal::get(cx);
        let content: AnyElement = match self.page {
            Page::Library => self.render_library(&pal, window, cx).into_any_element(),
            Page::Uploads => self.render_uploads(&pal, cx).into_any_element(),
            Page::Maintenance => self.render_maintenance(&pal, cx).into_any_element(),
            Page::Settings => self.render_settings(&pal, cx).into_any_element(),
        };
        let overlay_open = self.sheet.is_some() || self.run.is_some();
        div()
            .size_full()
            .relative()
            .bg(pal.surface)
            .text_color(pal.on_surface)
            .child(
                h_flex()
                    .size_full()
                    .items_start()
                    .child(self.render_sidebar(&pal, cx))
                    .child(div().flex_1().h_full().min_w_0().child(content)),
            )
            .when(self.loose_open && !overlay_open, |d| d.child(self.render_loose(&pal, cx)))
            .when_some(self.subs.as_ref().filter(|_| !overlay_open), |d, s| {
                d.child(self.render_subs(&pal, s, cx))
            })
            .when(overlay_open, |d| d.child(self.render_sheet(&pal, cx)))
            .children(self.message.clone().map(|m| {
                div().absolute().bottom_6().left_0().right_0().flex().justify_center().child(
                    div()
                        .px_4()
                        .py_2()
                        .rounded_lg()
                        .shadow_lg()
                        .bg(pal.inverse_surface)
                        .text_color(pal.inverse_on_surface)
                        .text_sm()
                        .child(m),
                )
            }))
    }
}

use gpui::prelude::FluentBuilder;

impl AppView {
    fn render_sidebar(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let nav = |id: &'static str,
                   icon: Icon,
                   label: &'static str,
                   badge: Option<String>,
                   page: Page,
                   cx: &mut Context<Self>| {
            let selected = self.page == page;
            h_flex()
                .id(id)
                .gap_3()
                .px_3()
                .py_2()
                .rounded_full()
                .cursor_pointer()
                .text_sm()
                .when(selected, |d| {
                    d.bg(pal.secondary_container)
                        .text_color(pal.on_secondary_container)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!selected, |d| d.text_color(pal.on_surface_variant).hover(|s| s.bg(pal.surface_high)))
                .child(icon.small())
                .child(div().flex_1().child(label))
                .children(badge.map(|b| pill(pal.primary_container, pal.on_primary_container, b)))
                .on_click(cx.listener(move |this, _, _, cx| this.set_page(page, cx)))
        };
        // Progresso do envio enquanto roda; senão, quantos itens esperam.
        let upload_badge = if self.up.running {
            Some(format!("{}%", self.up.sent_bytes() * 100 / self.up.total_bytes().max(1)))
        } else {
            Some(self.up.open_items().count()).filter(|n| *n > 0).map(|n| n.to_string())
        };
        let server = self.settings.server();
        let subtitle: SharedString = if server.is_complete() {
            format!("//{}/{}", self.settings.host, server.share).into()
        } else {
            "não configurado".into()
        };

        v_flex()
            .w(px(256.))
            .h_full()
            .flex_none()
            .p_3()
            .gap_1()
            .bg(pal.surface_container)
            .border_r_1()
            .border_color(pal.outline_variant)
            .child(
                v_flex()
                    .px_3()
                    .pt_2()
                    .pb_4()
                    .child(div().text_lg().font_weight(FontWeight::BOLD).child("Deco DLNA"))
                    .child(div().text_xs().text_color(pal.on_surface_variant).child(subtitle)),
            )
            .child(nav("nav-lib", Icon::new(IconName::FolderOpen), "Biblioteca", None, Page::Library, cx))
            .child(nav(
                "nav-up",
                Icon::new(Lucide::HardDriveUpload),
                "Enviar",
                upload_badge,
                Page::Uploads,
                cx,
            ))
            .child(nav("nav-man", Icon::new(IconName::Settings2), "Manutenção", None, Page::Maintenance, cx))
            .child(nav("nav-cfg", Icon::new(IconName::Settings), "Configurações", None, Page::Settings, cx))
            .child(div().flex_1())
            .children(self.index.as_ref().map(|idx| {
                let active = idx.count(Area::Videos);
                let limit = self.limit();
                let st = limit_state(pal, active, limit);
                v_flex()
                    .gap_2()
                    .p_4()
                    .rounded_xl()
                    .bg(pal.surface_lowest)
                    .border_1()
                    .border_color(pal.outline_variant)
                    .child(div().text_xs().text_color(pal.on_surface_variant).child("Visíveis no DLNA"))
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap_1()
                            .child(div().text_2xl().font_weight(FontWeight::BOLD).child(fmt_count(active)))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(pal.on_surface_variant)
                                    .child(format!("/ {}", fmt_count(limit))),
                            ),
                    )
                    .child(bar(pal, active as f32 / limit.max(1) as f32, st.color))
                    .child(
                        h_flex()
                            .justify_between()
                            .text_xs()
                            .child(
                                div().text_color(st.color).font_weight(FontWeight::SEMIBOLD).child(st.label),
                            )
                            .child(
                                div()
                                    .text_color(pal.on_surface_variant)
                                    .child(format!("{}%", active * 100 / limit.max(1))),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.on_surface_variant)
                            .child(format!("Total no HD: {}", fmt_count(idx.files.len()))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.on_surface_variant)
                            .child(format!("Último scan: {}", fmt_date(idx.scanned_at))),
                    )
            }))
            .child(
                div().pt_2().child(
                    Button::new("rescan")
                        .icon(IconName::RefreshCw)
                        .label(if self.scanning { "Escaneando…" } else { "Reescanear" })
                        .outline()
                        .w_full()
                        .loading(self.scanning)
                        .disabled(self.busy() || !server.is_complete())
                        .on_click(cx.listener(|this, _, _, cx| this.rescan(cx))),
                ),
            )
    }
}
