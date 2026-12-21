//! Confirmação → execução item a item → resultado (o `ActionSheet` do Android),
//! num cartão no centro da janela.

use super::widgets::*;
use crate::app::{AppView, RunUi, SheetUi, StepState};
use crate::theme::Pal;
use deco_core::{base_name, fmt_count, parent_share};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, relative,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::spinner::Spinner;
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex, v_flex};

/// Título, descrição, impacto (antes, depois), linhas, rótulo do botão e se é perigoso.
type Confirm = (String, String, Option<(usize, usize)>, Vec<(String, String)>, &'static str, bool);

impl AppView {
    pub(super) fn render_sheet(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let body: AnyElement = match (&self.run, &self.sheet) {
            (Some(run), _) => self.render_run(pal, run, cx).into_any_element(),
            (None, Some(sheet)) => self.render_confirm(pal, sheet, cx).into_any_element(),
            _ => div().into_any_element(),
        };
        let running = self.run.as_ref().is_some_and(|r| r.running);
        div()
            .id("scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(pal.scrim.opacity(0.45))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !running {
                    this.dismiss_sheet(cx)
                }
            }))
            .child(
                div()
                    .id("sheet-card")
                    .w(px(560.))
                    .max_h(relative(0.86))
                    .flex()
                    .flex_col()
                    .rounded_2xl()
                    .shadow_2xl()
                    .bg(pal.surface_container)
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(body),
            )
    }

    fn render_confirm(&self, pal: &Pal, sheet: &SheetUi, cx: &mut Context<Self>) -> impl IntoElement {
        let limit = self.limit();
        let (title, desc, impact, lines, confirm_label, danger): Confirm = match sheet {
            SheetUi::Move { items, visible, from, to, .. } => (
                if *visible { "Tornar visível no DLNA?" } else { "Ocultar do DLNA?" }.into(),
                format!(
                    "Move {} item(ns) para {} no HD do Deco.",
                    items.len(),
                    if *visible { "Videos/" } else { ".Arquivo/" }
                ),
                Some((*from, *to)),
                items
                    .iter()
                    .map(|i| {
                        (i.name.clone(), format!("{} vídeos", fmt_count(if *visible { i.inactive } else { i.active })))
                    })
                    .collect(),
                if *visible { "Tornar visível" } else { "Ocultar" },
                false,
            ),
            SheetUi::HideAll { items, from } => (
                "Ocultar tudo?".into(),
                "Move todas as pastas de Videos/ para .Arquivo/. O DLNA fica vazio até você tornar algo visível.".into(),
                Some((*from, 0)),
                items.iter().map(|i| (i.name.clone(), format!("{} vídeos", fmt_count(i.active)))).collect(),
                "Ocultar tudo",
                true,
            ),
            SheetUi::Fix(plan) => (
                format!("Renomear {} pasta(s)?", plan.len()),
                "Remove ( ) [ ] { } ! @ # $ % ^ & + = dos nomes. Dá para desfazer depois, inclusive pelo script de PC."
                    .into(),
                None,
                plan.iter()
                    .map(|p| {
                        let where_ = parent_share(&p.old_path).replace('\\', "/");
                        (p.old_name().to_string(), format!("→ {}  ·  em {}/", p.new_name(), where_))
                    })
                    .collect(),
                "Renomear",
                false,
            ),
            SheetUi::Undo(entries) => (
                format!("Desfazer {} renomeação(ões)?", entries.len()),
                "Volta os nomes originais, das pastas mais rasas para as mais fundas.".into(),
                None,
                entries
                    .iter()
                    .map(|e| {
                        (
                            base_name(&e.new_path).to_string(),
                            format!(
                                "← {}{}",
                                base_name(&e.old_path),
                                if e.exists { "" } else { "  ·  (aparece depois da pasta-mãe)" }
                            ),
                        )
                    })
                    .collect(),
                "Restaurar nomes",
                false,
            ),
            SheetUi::ClearMap(n) => (
                "Limpar o mapa de renomeações?".into(),
                format!("Há {n} registro(s), mas nenhuma dessas pastas existe mais com o nome novo."),
                None,
                Vec::new(),
                "Limpar mapa",
                true,
            ),
            SheetUi::Reset { renames, from, to } => (
                "Reset completo?".into(),
                format!("1. Desfaz {renames} renomeação(ões) de pastas\n2. Move tudo de .Arquivo/ para Videos/"),
                Some((*from, *to)),
                Vec::new(),
                "Executar reset",
                true,
            ),
        };
        let over = impact.is_some_and(|(_, to)| to > limit);
        let blocked = over && !self.over_limit_ack;
        let total_lines = lines.len();

        v_flex()
            .min_h_0()
            .child(
                v_flex()
                    .p_6()
                    .pb_3()
                    .gap_2()
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(title))
                    .children(desc.lines().map(|l| muted(pal, l.to_string())).collect::<Vec<_>>()),
            )
            .children(impact.map(|(from, to)| {
                let st = limit_state(pal, to, limit);
                v_flex()
                    .mx_6()
                    .mb_3()
                    .p_4()
                    .gap_2()
                    .rounded_xl()
                    .bg(pal.surface_lowest)
                    .child(
                        h_flex().justify_between().child(div().text_sm().child("Visíveis no DLNA")).child(
                            div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(st.color).child(
                                format!("{} → {} / {}", fmt_count(from), fmt_count(to), fmt_count(limit)),
                            ),
                        ),
                    )
                    .child(bar(pal, to as f32 / limit.max(1) as f32, st.color))
                    .when(over, |d| {
                        d.child(div().text_sm().text_color(pal.error).child(format!(
                            "Passa do limite em {} vídeos: o indexador do Deco tende a travar.",
                            fmt_count(to - limit)
                        )))
                        .child(
                            Checkbox::new("ack-over")
                                .checked(self.over_limit_ack)
                                .label("Entendo que o DLNA vai passar do limite e pode travar.")
                                .on_click(cx.listener(|this, v: &bool, _, cx| {
                                    this.over_limit_ack = *v;
                                    cx.notify();
                                })),
                        )
                    })
            }))
            .when(total_lines > 0, |d| {
                d.child(
                    div()
                        .id("confirm-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .mx_6()
                        .rounded_xl()
                        .border_1()
                        .border_color(pal.outline_variant)
                        .children(lines.into_iter().enumerate().map(|(i, (a, b))| {
                            h_flex()
                                .px_4()
                                .py_2()
                                .gap_3()
                                .when(i > 0, |d| d.border_t_1().border_color(pal.outline_variant))
                                .child(div().flex_1().min_w_0().text_sm().truncate().child(a))
                                .child(div().text_xs().text_color(pal.on_surface_variant).child(b))
                        })),
                )
            })
            .child(
                h_flex()
                    .p_6()
                    .pt_4()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("cancel")
                            .label("Cancelar")
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_sheet(cx))),
                    )
                    .child({
                        let b = Button::new("confirm")
                            .label(confirm_label.to_string())
                            .disabled(blocked)
                            .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)));
                        if danger || over { b.danger() } else { b.primary() }
                    }),
            )
    }

    fn render_run(&self, pal: &Pal, run: &RunUi, cx: &mut Context<Self>) -> impl IntoElement {
        let total = run.steps.len();
        let title = if run.running {
            format!("{}…", run.title)
        } else if run.fatal.is_some() {
            "Interrompido por erro".into()
        } else if run.stopped {
            "Interrompido".into()
        } else if run.failed() > 0 {
            "Concluído com falhas".into()
        } else {
            "Concluído".into()
        };
        let summary = if run.running {
            if total > 0 { format!("{} de {total}…", run.done()) } else { "Preparando…".into() }
        } else {
            let mut s = format!("{} de {total} ok", run.ok());
            if run.failed() > 0 {
                s.push_str(&format!(" · {} falhou", run.failed()));
            }
            s
        };
        let frac = if total > 0 { run.done() as f32 / total as f32 } else { 0.0 };
        let bar_color = if run.failed() > 0 { pal.parcial } else { pal.primary };

        v_flex()
            .min_h_0()
            .child(
                v_flex()
                    .p_6()
                    .pb_3()
                    .gap_2()
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(muted(pal, summary))
                    .child(bar(pal, frac, bar_color))
                    .children(run.fatal.clone().map(|f| div().text_sm().text_color(pal.error).child(f))),
            )
            .child(
                div()
                    .id("run-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .mx_6()
                    .rounded_xl()
                    .border_1()
                    .border_color(pal.outline_variant)
                    .children(run.steps.iter().enumerate().map(|(i, s)| {
                        let icon: AnyElement = match s.state {
                            StepState::Pending => div()
                                .size(px(8.))
                                .mx_1()
                                .rounded_full()
                                .bg(pal.outline_variant)
                                .into_any_element(),
                            StepState::Running => {
                                Spinner::new().small().color(pal.primary).into_any_element()
                            }
                            StepState::Ok => Icon::new(IconName::CircleCheck)
                                .small()
                                .text_color(pal.visivel)
                                .into_any_element(),
                            StepState::Failed => {
                                Icon::new(IconName::CircleX).small().text_color(pal.error).into_any_element()
                            }
                        };
                        h_flex()
                            .px_4()
                            .py_2()
                            .gap_3()
                            .when(i > 0, |d| d.border_t_1().border_color(pal.outline_variant))
                            .child(div().w(px(18.)).flex().justify_center().child(icon))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_sm()
                                            .truncate()
                                            .when(s.state == StepState::Pending, |d| {
                                                d.text_color(pal.on_surface_variant)
                                            })
                                            .child(s.label.clone()),
                                    )
                                    .children(
                                        s.error
                                            .clone()
                                            .map(|e| div().text_xs().text_color(pal.error).child(e)),
                                    ),
                            )
                    })),
            )
            .child(h_flex().p_6().pt_4().gap_2().justify_end().child(if run.running {
                Button::new("stop")
                    .label(if run.stop_requested {
                        "Parando após a atual…"
                    } else {
                        "Parar após a atual"
                    })
                    .outline()
                    .disabled(run.stop_requested)
                    .on_click(cx.listener(|this, _, _, cx| this.request_stop(cx)))
                    .into_any_element()
            } else {
                Button::new("close")
                    .label("Fechar")
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| this.dismiss_sheet(cx)))
                    .into_any_element()
            }))
    }
}
