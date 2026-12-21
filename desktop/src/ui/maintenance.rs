//! Manutenção: nomes de pastas, ações globais e estado das pastas no HD.

use super::widgets::*;
use crate::app::AppView;
use crate::theme::Pal;
use deco_core::{Area, base_name, fmt_count, has_problem_chars, human_size, is_hidden};
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex, v_flex};

impl AppView {
    pub(super) fn render_maintenance(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let can_act = self.can_act();
        let problem_dirs = self
            .index
            .as_ref()
            .map(|i| {
                i.dirs
                    .iter()
                    .filter(|d| {
                        let n = base_name(&d.rel);
                        !is_hidden(n) && has_problem_chars(n)
                    })
                    .count()
            })
            .unwrap_or(0);
        let stats = |a: Area| self.index.as_ref().map(|i| i.stats(a)).unwrap_or((0, 0));

        div().id("maintenance").size_full().overflow_y_scroll().child(
            v_flex()
                .max_w(px(820.))
                .px_6()
                .py_5()
                .gap_5()
                .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child("Manutenção"))
                // Nomes de pastas
                .child(
                    v_flex()
                        .gap_2()
                        .child(section_title(pal, "Nomes de pastas"))
                        .child(
                            card(pal)
                                .child(row_title(
                                    pal,
                                    IconName::TriangleAlert,
                                    if problem_dirs == 0 {
                                        "Nenhuma pasta com problema".to_string()
                                    } else {
                                        format!("{problem_dirs} pasta(s) com ( ) [ ] ! … no nome")
                                    },
                                ))
                                .child(muted(
                                    pal,
                                    "Remove ( ) [ ] { } ! @ # $ % ^ & + = dos nomes. Dá para desfazer depois, inclusive pelo script de PC.",
                                ))
                                .child(
                                    h_flex().pt_1().child(
                                        Button::new("fix")
                                            .label("Corrigir nomes incompatíveis")
                                            .primary()
                                            .small()
                                            .loading(self.preparing)
                                            .disabled(!can_act || problem_dirs == 0)
                                            .on_click(cx.listener(|this, _, _, cx| this.request_fix_names(cx))),
                                    ),
                                ),
                        )
                        .child(
                            card(pal)
                                .child(row_title(
                                    pal,
                                    IconName::Undo2,
                                    if self.renames.is_empty() {
                                        "Nenhuma renomeação registrada".to_string()
                                    } else {
                                        format!("{} registrada(s), compatível com o script de PC", self.renames.len())
                                    },
                                ))
                                .when(!self.renames.is_empty(), |d| {
                                    d.child(
                                        v_flex().gap_1().children(self.renames.iter().take(8).map(|(now, orig)| {
                                            div()
                                                .text_sm()
                                                .text_color(pal.on_surface_variant)
                                                .child(format!("{now}  ←  {orig}"))
                                        })),
                                    )
                                    .when(self.renames.len() > 8, |d| {
                                        d.child(muted(pal, format!("e mais {}…", self.renames.len() - 8)))
                                    })
                                })
                                .child(
                                    h_flex().pt_1().child(
                                        Button::new("undo")
                                            .label("Restaurar nomes")
                                            .outline()
                                            .small()
                                            .disabled(!can_act || self.renames.is_empty())
                                            .on_click(cx.listener(|this, _, _, cx| this.request_undo_names(cx))),
                                    ),
                                ),
                        ),
                )
                // Ações globais
                .child(
                    v_flex()
                        .gap_2()
                        .child(section_title(pal, "Ações globais"))
                        .child(
                            card(pal)
                                .child(row_title(pal, IconName::EyeOff, "Ocultar tudo".to_string()))
                                .child(muted(
                                    pal,
                                    "Move todas as pastas de Videos/ para .Arquivo/. O DLNA fica vazio até você tornar algo visível.",
                                ))
                                .child(
                                    h_flex().pt_1().child(
                                        Button::new("hide-all")
                                            .label("Ocultar tudo")
                                            .outline()
                                            .small()
                                            .disabled(!can_act)
                                            .on_click(cx.listener(|this, _, _, cx| this.request_hide_all(cx))),
                                    ),
                                ),
                        )
                        .child(
                            card(pal)
                                .child(row_title(pal, IconName::RotateCw, "Reset completo".to_string()))
                                .child(muted(
                                    pal,
                                    "Desfaz todas as renomeações e move tudo de .Arquivo/ para Videos/, como no começo.",
                                ))
                                .child(
                                    h_flex().pt_1().child(
                                        Button::new("reset")
                                            .label("Reset completo")
                                            .danger()
                                            .small()
                                            .disabled(!can_act)
                                            .on_click(cx.listener(|this, _, _, cx| this.request_reset(cx))),
                                    ),
                                ),
                        ),
                )
                // Estado das pastas
                .child(
                    v_flex().gap_2().child(section_title(pal, "Estado das pastas no HD")).child(
                        h_flex()
                            .gap_3()
                            .child(area_tile(pal, "Videos/", "visível pro DLNA", stats(Area::Videos), true))
                            .child(area_tile(pal, ".Arquivo/", "oculto", stats(Area::Arquivo), false)),
                    ),
                ),
        )
    }
}

fn row_title(pal: &Pal, icon: IconName, text: String) -> impl IntoElement {
    h_flex()
        .gap_2()
        .child(Icon::new(icon).small().text_color(pal.on_surface_variant))
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(text))
}

fn area_tile(
    pal: &Pal,
    name: &str,
    role: &str,
    (count, bytes): (usize, u64),
    visible: bool,
) -> impl IntoElement {
    let (bg, fg) = if visible {
        (pal.visivel_container, pal.on_visivel_container)
    } else {
        (pal.surface_high, pal.on_surface)
    };
    v_flex()
        .flex_1()
        .p_4()
        .gap_1()
        .rounded_xl()
        .bg(bg)
        .text_color(fg)
        .child(
            h_flex()
                .gap_2()
                .child(Icon::new(IconName::HardDrive).small())
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(name.to_string())),
        )
        .child(div().text_2xl().font_weight(FontWeight::BOLD).child(format!("{} vídeos", fmt_count(count))))
        .child(div().text_xs().child(format!("{} · {role}", human_size(bytes))))
}
