//! Biblioteca: navegação por níveis, busca, filtros, seleção e a chave de cada linha.
//! Regras iguais às do app Android: tocar na linha abre a pasta (na linha de arquivos
//! soltos abre a lista deles), a chave mostra/oculta e o ícone à esquerda seleciona.

use super::widgets::*;
use crate::app::{AppView, Filter, Page};
use crate::theme::Pal;
use deco_core::{LevelItem, fmt_count};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::Input;
use gpui_component::switch::Switch;
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex, v_flex};
use std::sync::atomic::Ordering;

impl AppView {
    pub(super) fn render_library(
        &self,
        pal: &Pal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let _ = window;
        let configured = self.settings.server().is_complete();
        v_flex()
            .size_full()
            .child(self.render_toolbar(pal, cx))
            .child(
                v_flex()
                    .px_6()
                    .gap_2()
                    .children(self.render_banners(pal, cx))
                    .when(configured && self.index.is_some(), |d| d.child(self.render_filters(pal, cx))),
            )
            .child(div().flex_1().min_h_0().child(if !configured {
                empty_state(
                    pal,
                    IconName::HardDrive,
                    "Conecte ao seu Deco",
                    "Informe o IP do Deco e o nome do compartilhamento do HD USB para começar.",
                    Some(
                        Button::new("go-settings")
                            .primary()
                            .label("Configurar conexão")
                            .on_click(cx.listener(|this, _, _, cx| this.set_page(Page::Settings, cx)))
                            .into_any_element(),
                    ),
                )
                .into_any_element()
            } else if self.index.is_none() {
                if self.scanning {
                    empty_state(
                        pal,
                        IconName::LoaderCircle,
                        "Lendo a biblioteca pela primeira vez…",
                        "",
                        None,
                    )
                    .into_any_element()
                } else {
                    empty_state(pal, IconName::Inbox, "Faça um scan da biblioteca primeiro.", "", None)
                        .into_any_element()
                }
            } else {
                self.render_list(pal, cx).into_any_element()
            }))
            .when(!self.selected.is_empty(), |d| d.child(self.render_selection_bar(pal, cx)))
    }

    fn render_toolbar(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let mut crumbs: Vec<AnyElement> = Vec::new();
        let names: Vec<String> =
            std::iter::once("Início".to_string()).chain(self.path.iter().cloned()).collect();
        let last = names.len() - 1;
        for (depth, name) in names.into_iter().enumerate() {
            if depth > 0 {
                crumbs.push(
                    Icon::new(IconName::ChevronRight)
                        .xsmall()
                        .text_color(pal.on_surface_variant)
                        .into_any_element(),
                );
            }
            let current = depth == last;
            crumbs.push(
                div()
                    .id(("crumb", depth))
                    .px_1p5()
                    .py_0p5()
                    .rounded_md()
                    .text_lg()
                    .when(current, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .when(!current, |d| {
                        d.text_color(pal.on_surface_variant)
                            .cursor_pointer()
                            .hover(|s| s.bg(pal.surface_high))
                    })
                    .child(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if !current {
                            this.navigate_to(depth, window, cx)
                        }
                    }))
                    .into_any_element(),
            );
        }
        h_flex()
            .px_6()
            .pt_5()
            .pb_3()
            .gap_3()
            .child(h_flex().flex_1().min_w_0().gap_0p5().overflow_hidden().children(crumbs))
            .when(self.index.is_some(), |d| {
                d.child(
                    Button::new("upload-here")
                        .icon(Icon::new(gpui_kit_assets::IconName::Upload))
                        .label("Enviar para cá")
                        .outline()
                        .small()
                        .tooltip("Enviar arquivos do PC para esta pasta")
                        .on_click(cx.listener(|this, _, _, cx| this.upload_here(cx))),
                )
            })
            .child(div().w(px(280.)).child(
                Input::new(&self.search).prefix(Icon::new(IconName::Search).small()).cleanable(true).small(),
            ))
    }

    fn render_banners(&self, pal: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut v = Vec::new();
        if self.scanning {
            let (dirs, vids) =
                (self.scan_progress.0.load(Ordering::Relaxed), self.scan_progress.1.load(Ordering::Relaxed));
            let body = match &self.index {
                Some(idx) => format!(
                    "{} pastas, {} vídeos lidos. Mostrando dados de {} até terminar.",
                    fmt_count(dirs),
                    fmt_count(vids),
                    fmt_date(idx.scanned_at)
                ),
                None => format!("{} pastas, {} vídeos lidos.", fmt_count(dirs), fmt_count(vids)),
            };
            v.push(
                banner(
                    pal.secondary_container,
                    pal.on_secondary_container,
                    "Escaneando…",
                    Some(body),
                    vec![
                        Button::new("stop-scan")
                            .label("Parar")
                            .ghost()
                            .small()
                            .on_click(cx.listener(|this, _, _, _| this.stop_scan()))
                            .into_any_element(),
                    ],
                )
                .into_any_element(),
            );
        }
        if let Some(err) = &self.error {
            let title = if err.connection { "Não consegui conectar ao Deco" } else { "Algo deu errado" };
            let mut body = err.message.clone();
            body.push_str(" As ações ficam bloqueadas até reconectar.");
            if let Some(idx) = &self.index {
                body.push_str(&format!(" Os dados abaixo são de {}.", fmt_date(idx.scanned_at)));
            }
            v.push(
                banner(
                    pal.error_container,
                    pal.on_error_container,
                    title,
                    Some(body),
                    vec![
                        Button::new("retry")
                            .label("Tentar de novo")
                            .small()
                            .disabled(self.busy())
                            .on_click(cx.listener(|this, _, _, cx| this.rescan(cx)))
                            .into_any_element(),
                    ],
                )
                .into_any_element(),
            );
        }
        if self.settings.pending_restart {
            v.push(
                banner(
                    pal.visivel_container,
                    pal.on_visivel_container,
                    "Para ver as mudanças na TV, saia e entre de novo no app de mídia.",
                    None,
                    vec![
                        Button::new("ack-restart")
                            .label("Entendi")
                            .ghost()
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_restart(cx)))
                            .into_any_element(),
                    ],
                )
                .into_any_element(),
            );
        }
        v
    }

    fn render_filters(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let level = self.index.as_ref().map(|i| i.level(&self.path_string())).unwrap_or_default();
        let (active, total) = level.iter().fold((0, 0), |(a, t), i| (a + i.active, t + i.total()));
        let chip = |id: &'static str, label: &'static str, f: Filter, cx: &mut Context<Self>| {
            let on = self.filter == f;
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded_lg()
                .border_1()
                .text_sm()
                .cursor_pointer()
                .when(on, |d| {
                    d.bg(pal.secondary_container)
                        .border_color(pal.secondary_container)
                        .text_color(pal.on_secondary_container)
                })
                .when(!on, |d| d.border_color(pal.outline_variant).hover(|s| s.bg(pal.surface_high)))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.set_filter(f, cx)))
        };
        h_flex()
            .py_1()
            .gap_2()
            .child(chip("f-all", "Todos", Filter::All, cx))
            .child(chip("f-vis", "Visíveis", Filter::Visible, cx))
            .child(chip("f-par", "Parciais", Filter::Partial, cx))
            .child(chip("f-hid", "Ocultos", Filter::Hidden, cx))
            .child(div().flex_1())
            .child(div().text_sm().text_color(pal.on_surface_variant).child(format!(
                "Nesta pasta: {} / {} visíveis",
                fmt_count(active),
                fmt_count(total)
            )))
    }

    fn render_list(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.visible_items(cx);
        if items.is_empty() {
            return empty_state(pal, IconName::Search, "Nada por aqui", "Limpe o filtro ou a busca.", None)
                .into_any_element();
        }
        let can_act = self.can_act();
        let rows: Vec<AnyElement> = items
            .into_iter()
            .enumerate()
            .map(|(i, item)| self.render_row(pal, i, item, can_act, cx))
            .collect();
        div()
            .id("level-list")
            .size_full()
            .overflow_y_scroll()
            .px_4()
            .pb_4()
            .child(
                div()
                    .px_2()
                    .pt_1()
                    .pb_2()
                    .text_xs()
                    .text_color(pal.on_surface_variant)
                    .child("Clique para abrir · caixa à esquerda seleciona · chave mostra/oculta"),
            )
            .children(rows)
            .into_any_element()
    }

    fn render_row(
        &self,
        pal: &Pal,
        i: usize,
        item: LevelItem,
        can_act: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (color, status) = item_status(pal, &item);
        let selected = self.selected.contains(&item.name);
        let (name_sel, name_open, item_sw) = (item.name.clone(), item.name.clone(), item.clone());
        let is_loose = item.is_loose;
        h_flex()
            .id(("row", i))
            .gap_3()
            .px_3()
            .py_2()
            .rounded_lg()
            .cursor_pointer()
            .when(selected, |d| d.bg(pal.secondary_container))
            .when(!selected, |d| d.hover(|s| s.bg(pal.surface_low)))
            .child(
                Checkbox::new(("sel", i))
                    .checked(selected)
                    .tooltip(format!("Selecionar {}", item.name))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_select(&name_sel, cx))),
            )
            .child(
                div()
                    .size(px(36.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded_lg()
                    .bg(if item.fully_active() {
                        pal.visivel_container
                    } else if item.partial() {
                        pal.parcial_container
                    } else {
                        pal.surface_high
                    })
                    .child(
                        Icon::new(if is_loose { IconName::File } else { IconName::Folder })
                            .small()
                            .text_color(color),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .when(is_loose, |d| d.italic())
                            .child(item.name.clone()),
                    )
                    .child(div().text_xs().text_color(color).child(status)),
            )
            .when(!is_loose, |d| {
                d.child(Icon::new(IconName::ChevronRight).small().text_color(pal.on_surface_variant))
            })
            .child(
                div().id(("sw-wrap", i)).on_click(|_, _, cx| cx.stop_propagation()).child(
                    Switch::new(("sw", i))
                        .checked(item.fully_active())
                        .disabled(!can_act)
                        .tooltip(if item.fully_active() { "Ocultar" } else { "Tornar visível" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let visible = !item_sw.fully_active();
                            this.request_move(vec![item_sw.clone()], visible, cx)
                        })),
                ),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if is_loose { this.open_loose(cx) } else { this.navigate_into(&name_open, window, cx) }
            }))
            .into_any_element()
    }

    fn render_selection_bar(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.visible_items(cx);
        let chosen: Vec<&LevelItem> = items.iter().filter(|i| self.selected.contains(&i.name)).collect();
        let videos: usize = chosen.iter().map(|i| i.total()).sum();
        let all: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
        let can_act = self.can_act();
        h_flex()
            .mx_6()
            .mb_4()
            .px_4()
            .py_2()
            .gap_2()
            .rounded_xl()
            .shadow_md()
            .bg(pal.surface_highest)
            .child(
                Button::new("sel-clear")
                    .icon(IconName::Close)
                    .ghost()
                    .small()
                    .tooltip("Sair da seleção")
                    .on_click(cx.listener(|this, _, _, cx| this.clear_selection(cx))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} selecionado(s)", self.selected.len())),
                    )
                    .child(div().text_xs().text_color(pal.on_surface_variant).child(format!(
                        "{} item(ns) · {} vídeo(s)",
                        chosen.len(),
                        fmt_count(videos)
                    ))),
            )
            .child(
                Button::new("sel-all")
                    .label("Selecionar tudo")
                    .ghost()
                    .small()
                    .on_click(cx.listener(move |this, _, _, cx| this.select_all(all.clone(), cx))),
            )
            .child(
                Button::new("sel-hide")
                    .icon(IconName::EyeOff)
                    .label("Ocultar")
                    .outline()
                    .small()
                    .disabled(!can_act)
                    .on_click(cx.listener(|this, _, _, cx| this.request_move_selected(false, cx))),
            )
            .child(
                Button::new("sel-show")
                    .icon(IconName::Eye)
                    .label("Tornar visível")
                    .primary()
                    .small()
                    .disabled(!can_act)
                    .on_click(cx.listener(|this, _, _, cx| this.request_move_selected(true, cx))),
            )
    }
}

fn empty_state(
    pal: &Pal,
    icon: IconName,
    title: &str,
    body: &str,
    action: Option<AnyElement>,
) -> impl IntoElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .p_8()
        .child(Icon::new(icon).large().text_color(pal.on_surface_variant))
        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
        .when(!body.is_empty(), |d| {
            d.child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_sm()
                    .text_color(pal.on_surface_variant)
                    .child(body.to_string()),
            )
        })
        .children(action)
}
