//! Painel "Ajustar legendas": análise, prévia por arquivo e resultado.

use super::widgets::*;
use crate::app::AppView;
use crate::subs::{SubFile, SubKind, SubState, SubsPhase, SubsUi};
use crate::theme::Pal;
use deco_core::fmt_count;
use deco_core::mkv::{Choice, Dialect, SubTrack};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, relative,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::spinner::Spinner;
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex, v_flex};

fn lang_name(code: &str) -> String {
    let base = code.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    match base.as_str() {
        "por" | "pt" => match code.to_ascii_lowercase().as_str() {
            "pt-br" => "Português (Brasil)",
            "pt-pt" => "Português (Portugal)",
            _ => "Português",
        },
        "eng" | "en" => "Inglês",
        "spa" | "es" => "Espanhol",
        "jpn" | "ja" => "Japonês",
        "ara" | "ar" => "Árabe",
        "fre" | "fra" | "fr" => "Francês",
        "ger" | "deu" | "de" => "Alemão",
        "ita" | "it" => "Italiano",
        "rus" | "ru" => "Russo",
        "chi" | "zho" | "zh" => "Chinês",
        "kor" | "ko" => "Coreano",
        "" | "und" => "Sem idioma",
        _ => return code.to_string(),
    }
    .to_string()
}

fn format_name(codec: &str) -> &str {
    match codec {
        "S_TEXT/UTF8" => "SRT",
        "S_TEXT/ASS" | "S_TEXT/SSA" => "ASS",
        "S_TEXT/WEBVTT" => "WebVTT",
        "S_HDMV/PGS" => "PGS, imagem",
        "S_VOBSUB" => "VobSub, imagem",
        other => other,
    }
}

/// `Inglês "Signs" (ASS)`
fn track_label(t: &SubTrack) -> String {
    let name = if t.name.is_empty() { String::new() } else { format!(" \"{}\"", t.name) };
    format!("{}{name} ({})", lang_name(&t.lang), format_name(&t.codec))
}

/// A legenda escolhida; reconhecida como PT-BR, diz isso no lugar do idioma marcado.
fn target_label(f: &SubFile) -> Option<String> {
    let t = f.track(f.target?)?;
    let is_br = matches!(f.choice, Choice::Found { id, dialect: Dialect::Brazil, .. } if id == t.id);
    Some(if is_br { track_label(&SubTrack { lang: "pt-BR".into(), ..t.clone() }) } else { track_label(t) })
}

fn active_label(f: &SubFile) -> String {
    let active: Vec<String> = f.tracks.iter().filter(|t| t.default).map(track_label).collect();
    if active.is_empty() { "nenhuma".into() } else { active.join(" e ") }
}

impl AppView {
    pub(super) fn render_subs(&self, pal: &Pal, s: &SubsUi, cx: &mut Context<Self>) -> impl IntoElement {
        let applying = s.phase == SubsPhase::Applying;
        div()
            .id("subs-scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(pal.scrim.opacity(0.45))
            .on_click(cx.listener(move |this, _, _, cx| this.close_subs(cx)))
            .child(
                v_flex()
                    .id("subs-card")
                    .w(px(760.))
                    .max_h(relative(0.88))
                    .rounded_2xl()
                    .shadow_2xl()
                    .bg(pal.surface_container)
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(self.render_subs_header(pal, s))
                    .when(s.phase != SubsPhase::Analyzing && s.error.is_none(), |d| {
                        d.child(self.render_subs_list(pal, s, cx))
                    })
                    .child(
                        h_flex()
                            .p_6()
                            .pt_4()
                            .gap_2()
                            .child(div().flex_1().when(
                                s.phase == SubsPhase::Preview && s.count(SubKind::AlreadyOk) > 0,
                                |d| {
                                    d.child(
                                        Checkbox::new("subs-ok")
                                            .checked(s.show_ok)
                                            .label(format!(
                                                "Mostrar os que já estão certos ({})",
                                                fmt_count(s.count(SubKind::AlreadyOk))
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| this.toggle_subs_ok(cx))),
                                    )
                                },
                            ))
                            .children(self.subs_buttons(s, applying, cx)),
                    ),
            )
    }

    fn subs_buttons(&self, s: &SubsUi, applying: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if applying {
            return vec![
                Button::new("subs-stop")
                    .label(if s.stop_requested { "Parando após o atual…" } else { "Parar após o atual" })
                    .outline()
                    .disabled(s.stop_requested)
                    .on_click(cx.listener(|this, _, _, cx| this.stop_subs(cx)))
                    .into_any_element(),
            ];
        }
        let n = s.to_change();
        let preview = s.phase == SubsPhase::Preview && n > 0;
        let close = Button::new("subs-close")
            .label(if preview || s.phase == SubsPhase::Analyzing { "Cancelar" } else { "Fechar" })
            .on_click(cx.listener(|this, _, _, cx| this.close_subs(cx)));
        let close = if preview || s.phase == SubsPhase::Analyzing { close.ghost() } else { close.primary() };
        let mut out = vec![close.into_any_element()];
        if preview {
            out.push(
                Button::new("subs-apply")
                    .label(format!("Ajustar {} arquivo{}", fmt_count(n), if n == 1 { "" } else { "s" }))
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| this.apply_subs(cx)))
                    .into_any_element(),
            );
        }
        out
    }

    fn render_subs_header(&self, pal: &Pal, s: &SubsUi) -> impl IntoElement {
        let total = s.files.len();
        let (title, summary, progress) = match s.phase {
            _ if s.error.is_some() => ("Ajustar legendas", String::new(), None),
            SubsPhase::Analyzing if total == 0 => {
                ("Analisando legendas…", "Lendo a pasta…".into(), Some(0.0))
            }
            SubsPhase::Analyzing => (
                "Analisando legendas…",
                format!("{} de {} arquivo(s)", fmt_count(s.analyzed()), fmt_count(total)),
                Some(s.analyzed() as f32 / total as f32),
            ),
            SubsPhase::Preview => {
                let mut parts = Vec::new();
                for (kind, text) in [
                    (SubKind::Change, "para ajustar"),
                    (SubKind::Attention, "para você conferir"),
                    (SubKind::NoPtBr, "sem legenda PT-BR"),
                    (SubKind::AlreadyOk, "já certo(s)"),
                ] {
                    let n = s.count(kind);
                    if n > 0 {
                        parts.push(format!("{} {text}", fmt_count(n)));
                    }
                }
                ("Ajustar legendas", parts.join(" · "), None)
            }
            SubsPhase::Applying | SubsPhase::Done => {
                let (ok, failed) = (s.applied(), s.failed());
                let all = ok
                    + failed
                    + s.to_change()
                    + s.files.iter().filter(|f| f.state == SubState::Applying).count();
                let mut text = format!("{} de {} ajustado(s)", fmt_count(ok), fmt_count(all));
                if failed > 0 {
                    text += &format!(" · {} com falha", fmt_count(failed));
                }
                let title = match s.phase {
                    SubsPhase::Applying => "Ajustando legendas…",
                    _ if failed > 0 => "Concluído com falhas",
                    _ if s.stop_requested && ok < all => "Interrompido",
                    _ => "Legendas ajustadas",
                };
                (title, text, Some((ok + failed) as f32 / all.max(1) as f32))
            }
        };
        v_flex()
            .p_6()
            .pb_3()
            .gap_2()
            .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().text_sm().truncate().text_color(pal.on_surface_variant).child(s.name.clone()))
            .when(!summary.is_empty(), |d| {
                d.child(div().text_sm().font_weight(FontWeight::MEDIUM).child(summary))
            })
            .children(progress.map(|p| bar(pal, p, pal.primary)))
            .children(s.error.clone().map(|e| div().text_sm().text_color(pal.error).child(e)))
            .when(s.phase == SubsPhase::Preview && s.to_change() > 0, |d| {
                d.child(muted(
                    pal,
                    "Só muda qual legenda abre por padrão: nenhuma é removida e o vídeo não é regravado. \
                     Se o arquivo ainda está em seed no torrent, ele deixa de bater com o original.",
                ))
            })
    }

    fn render_subs_list(&self, pal: &Pal, s: &SubsUi, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = s.phase == SubsPhase::Preview;
        let mut rows: Vec<(usize, &SubFile)> = s
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| match f.kind() {
                SubKind::AlreadyOk => preview && s.show_ok,
                SubKind::Change => true,
                _ => preview || matches!(f.state, SubState::Failed(_)),
            })
            .collect();
        rows.sort_by_key(|(n, f)| (f.kind(), *n));
        let empty = rows.is_empty();
        div()
            .id("subs-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .mx_6()
            .rounded_xl()
            .border_1()
            .border_color(pal.outline_variant)
            .when(empty, |d| {
                d.child(
                    h_flex()
                        .p_4()
                        .gap_3()
                        .child(Icon::new(IconName::CircleCheck).text_color(pal.visivel))
                        .child(div().text_sm().child("Tudo certo: a PT-BR já é a legenda padrão.")),
                )
            })
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(pos, (n, f))| self.render_sub_row(pal, s, pos, n, f, cx).into_any_element())
                    .collect::<Vec<_>>(),
            )
    }

    fn render_sub_row(
        &self,
        pal: &Pal,
        s: &SubsUi,
        pos: usize,
        n: usize,
        f: &SubFile,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let kind = f.kind();
        let expanded = s.expanded == Some(n);
        let can_choose = s.phase == SubsPhase::Preview && f.state == SubState::Ready && !f.tracks.is_empty();
        let icon: AnyElement = match (&f.state, kind) {
            (SubState::Applying, _) => Spinner::new().small().color(pal.primary).into_any_element(),
            (SubState::Failed(_), _) => {
                Icon::new(IconName::CircleX).small().text_color(pal.error).into_any_element()
            }
            (SubState::Applied, _) | (_, SubKind::AlreadyOk) => {
                Icon::new(IconName::CircleCheck).small().text_color(pal.visivel).into_any_element()
            }
            (_, SubKind::Attention) => {
                Icon::new(IconName::TriangleAlert).small().text_color(pal.parcial).into_any_element()
            }
            (_, SubKind::NoPtBr) => {
                Icon::new(IconName::Minus).small().text_color(pal.on_surface_variant).into_any_element()
            }
            _ => Icon::new(IconName::ArrowRight).small().text_color(pal.primary).into_any_element(),
        };
        let line = |label: &'static str, value: String, strong: bool| {
            h_flex()
                .gap_2()
                .text_xs()
                .child(div().w(px(44.)).flex_none().text_color(pal.on_surface_variant).child(label))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(strong, |d| d.text_color(pal.primary).font_weight(FontWeight::SEMIBOLD))
                        .when(!strong, |d| d.text_color(pal.on_surface_variant))
                        .child(value),
                )
        };
        let target = target_label(f);
        let details = v_flex().gap_0p5().map(|d| match (&f.state, kind) {
            (SubState::Failed(e), _) => d.child(div().text_xs().text_color(pal.error).child(e.clone())),
            (SubState::Applied, _) => d.children(target.map(|t| line("Padrão", t, false))),
            (_, SubKind::Change) => d
                .child(line("Agora", active_label(f), false))
                .children(target.map(|t| line("Vai ser", format!("{t} · {}", f.reason()), true))),
            (_, SubKind::AlreadyOk) => d.children(target.map(|t| line("Padrão", t, false))),
            (_, SubKind::Attention) => d
                .child(line("Agora", active_label(f), false))
                .child(div().text_xs().text_color(pal.parcial).child(f.reason())),
            _ => d.child(div().text_xs().text_color(pal.on_surface_variant).child(f.reason())),
        });

        v_flex()
            .when(pos > 0, |d| d.border_t_1().border_color(pal.outline_variant))
            .child(
                h_flex()
                    .px_4()
                    .py_2p5()
                    .gap_3()
                    .child(div().w(px(18.)).flex_none().flex().justify_center().child(icon))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(div().text_sm().truncate().child(f.label.clone()))
                            .child(details),
                    )
                    .when(can_choose, |d| {
                        let choose = kind == SubKind::Attention;
                        let b = Button::new(("subs-pick", n))
                            .label(if expanded {
                                "Fechar"
                            } else if choose {
                                "Escolher"
                            } else {
                                "Trocar"
                            })
                            .small()
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle_subs_tracks(n, cx)));
                        d.child(if choose && !expanded { b.outline() } else { b.ghost() })
                    }),
            )
            .when(expanded && can_choose, |d| {
                let option = |key: usize,
                              label: String,
                              active: bool,
                              id: Option<u64>,
                              cx: &mut Context<Self>| {
                    let selected = f.target == id;
                    h_flex()
                        .id(("subs-track", key))
                        .gap_3()
                        .px_3()
                        .py_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|s| s.bg(pal.surface_high))
                        .child(
                            div()
                                .size(px(14.))
                                .flex_none()
                                .rounded_full()
                                .border_2()
                                .border_color(if selected { pal.primary } else { pal.outline })
                                .when(selected, |d| d.bg(pal.primary)),
                        )
                        .child(div().flex_1().min_w_0().truncate().text_sm().child(label))
                        .when(active, |d| {
                            d.child(pill(pal.secondary_container, pal.on_secondary_container, "Ativa agora"))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.choose_sub(n, id, cx)))
                };
                d.child(
                    v_flex()
                        .ml(px(46.))
                        .mr_4()
                        .mb_3()
                        .p_1()
                        .rounded_lg()
                        .bg(pal.surface_lowest)
                        .children(
                            f.tracks
                                .iter()
                                .enumerate()
                                .map(|(k, t)| option(k + 1, track_label(t), t.default, Some(t.id), cx))
                                .collect::<Vec<_>>(),
                        )
                        .child(option(0, "Não mexer neste arquivo".into(), false, None, cx)),
                )
            })
    }
}
