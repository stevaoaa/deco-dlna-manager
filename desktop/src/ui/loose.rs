//! Arquivos soltos de um nível (só leitura, do índice em memória: sem rede).

use super::widgets::*;
use crate::app::AppView;
use crate::theme::Pal;
use deco_core::{Area, fmt_count, human_size};
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{IconName, Sizable, h_flex, v_flex};

impl AppView {
    pub(super) fn render_loose(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let path = self.path_string();
        let files: Vec<_> = self
            .index
            .as_ref()
            .map(|i| i.loose_files(&path).into_iter().cloned().collect())
            .unwrap_or_default();
        let visible = files.iter().filter(|f| f.area == Area::Videos).count();
        let folder = if path.is_empty() {
            "Início".to_string()
        } else {
            self.path.last().cloned().unwrap_or_default()
        };
        div()
            .id("loose-scrim")
            .absolute()
            .inset_0()
            .bg(pal.scrim.opacity(0.3))
            .on_click(cx.listener(|this, _, _, cx| this.close_loose(cx)))
            .child(
                v_flex()
                    .id("loose-panel")
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(px(440.))
                    .bg(pal.surface_container)
                    .shadow_2xl()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .p_5()
                            .gap_2()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("Arquivos soltos"),
                                    )
                                    .child(muted(
                                        pal,
                                        format!(
                                            "{} vídeo(s) em {folder} · {} visível(is) · {} oculto(s)",
                                            fmt_count(files.len()),
                                            fmt_count(visible),
                                            fmt_count(files.len() - visible)
                                        ),
                                    )),
                            )
                            .child(
                                Button::new("loose-close")
                                    .icon(IconName::Close)
                                    .ghost()
                                    .small()
                                    .tooltip("Fechar")
                                    .on_click(cx.listener(|this, _, _, cx| this.close_loose(cx))),
                            ),
                    )
                    .child(div().id("loose-list").flex_1().min_h_0().overflow_y_scroll().px_3().children(
                        files.into_iter().enumerate().map(|(i, f)| {
                            let vis = f.area == Area::Videos;
                            h_flex()
                                .px_2()
                                .py_2()
                                .gap_3()
                                .when(i > 0, |d| d.border_t_1().border_color(pal.outline_variant))
                                .child(div().size(px(8.)).rounded_full().bg(if vis {
                                    pal.visivel
                                } else {
                                    pal.outline
                                }))
                                .child(
                                    div().flex_1().min_w_0().text_sm().truncate().child(f.name().to_string()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.on_surface_variant)
                                        .child(human_size(f.size)),
                                )
                                .child(pill(
                                    if vis { pal.visivel_container } else { pal.surface_high },
                                    if vis { pal.on_visivel_container } else { pal.on_surface_variant },
                                    if vis { "Visível" } else { "Oculto" },
                                ))
                        }),
                    ))
                    .child(
                        div()
                            .p_5()
                            .text_xs()
                            .text_color(pal.on_surface_variant)
                            .child("A chave da linha mostra ou oculta todos eles juntos."),
                    ),
            )
    }
}
