//! Enviar: destino no HD, área (visível/oculto), arrastar e soltar ou escolher no PC,
//! e a fila com progresso, velocidade e tempo restante.

use super::widgets::*;
use crate::app::AppView;
use crate::subs::is_mkv;
use crate::theme::Pal;
use crate::uploads::{UpItem, UpState};
use deco_core::{Area, fmt_count};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, ExternalPaths, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex, v_flex};
use gpui_kit_assets::IconName as Lucide;

/// Quantas subpastas mostrar no seletor de destino antes de resumir.
const MAX_FOLDERS: usize = 200;
/// Quantos itens de uma pasta citar na linha da fila.
const MAX_CONTENTS: usize = 3;

pub fn fmt_bytes(b: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if b == 0 {
        return "0 MB".into();
    }
    let b = b as f64;
    if b >= 1024.0 * MB {
        format!("{:.1} GB", b / (1024.0 * MB)).replace('.', ",")
    } else if b >= MB {
        format!("{:.0} MB", b / MB)
    } else {
        format!("{:.0} KB", (b / 1024.0).max(1.0))
    }
}

pub fn fmt_speed(bps: f64) -> String {
    format!("{:.1} MB/s", bps / (1024.0 * 1024.0)).replace('.', ",")
}

pub fn fmt_eta(secs: u64) -> String {
    let min = secs.div_ceil(60);
    if min <= 1 {
        "menos de 1 min".into()
    } else if min < 60 {
        format!("{min} min")
    } else {
        format!("{} h {:02} min", min / 60, min % 60)
    }
}

impl AppView {
    pub(super) fn render_uploads(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let drop_bg = pal.primary_container;
        v_flex()
            .id("uploads")
            .size_full()
            .overflow_y_scroll()
            .px_6()
            .pt_5()
            .pb_8()
            .gap_4()
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(drop_bg))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.add_uploads(paths.paths().to_vec(), cx)))
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child("Enviar para o HD"))
                    .child(muted(pal, "Mande séries e filmes baixados no PC direto para o HD do Deco.")),
            )
            .child(self.render_destination(pal, cx))
            .child(self.render_pc_folder(pal, cx))
            .child(self.render_drop_zone(pal, cx))
            .child(self.render_queue(pal, cx))
            .child(muted(
                pal,
                "Cada arquivo é gravado como .parcial e só ganha o nome final no fim: a TV nunca vê vídeo pela \
                 metade. Se o envio parar (ou o app fechar), ele continua de onde parou. O Deco grava devagar, \
                 em torno de 1 a 5 MB/s.",
            ))
    }

    fn render_destination(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let up = &self.up;
        // Caminho
        let mut crumbs: Vec<AnyElement> = Vec::new();
        let names: Vec<String> =
            std::iter::once("Início".to_string()).chain(up.dest_path.iter().cloned()).collect();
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
                    .id(("up-crumb", depth))
                    .px_1p5()
                    .py_0p5()
                    .rounded_md()
                    .when(current, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .when(!current, |d| {
                        d.text_color(pal.on_surface_variant)
                            .cursor_pointer()
                            .hover(|s| s.bg(pal.surface_high))
                    })
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !current {
                            this.up_navigate_to(depth, cx)
                        }
                    }))
                    .into_any_element(),
            );
        }

        // Subpastas do destino atual
        let folders: Vec<_> = self
            .index
            .as_ref()
            .map(|idx| idx.level(&up.dest_path.join("/")))
            .unwrap_or_default()
            .into_iter()
            .filter(|i| !i.is_loose)
            .collect();
        let hidden = folders.len().saturating_sub(MAX_FOLDERS);
        let chips = folders.into_iter().take(MAX_FOLDERS).enumerate().map(|(n, item)| {
            let (color, _) = item_status(pal, &item);
            let it = item.clone();
            h_flex()
                .id(("up-folder", n))
                .gap_1p5()
                .px_2p5()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(pal.outline_variant)
                .text_sm()
                .cursor_pointer()
                .hover(|s| s.bg(pal.surface_high))
                .child(Icon::new(IconName::Folder).xsmall().text_color(color))
                .child(item.name.clone())
                .on_click(cx.listener(move |this, _, _, cx| this.up_navigate_into(&it, cx)))
        });

        let area_chip = |id: &'static str, area: Area, label: &'static str, cx: &mut Context<Self>| {
            let selected = up.dest_area == area;
            Button::new(id)
                .label(label)
                .small()
                .when(selected, |b| b.primary())
                .when(!selected, |b| b.outline())
                .disabled(up.running)
                .on_click(cx.listener(move |this, _, _, cx| this.set_dest_area(area, cx)))
        };

        let browsing = up.browsing && self.index.is_some();
        card(pal)
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(section_title(pal, "Destino no HD"))
                    .child(h_flex().flex_1().flex_wrap().items_center().gap_0p5().children(crumbs))
                    .child(
                        Button::new("dest-browse")
                            .icon(Icon::new(if browsing {
                                IconName::ChevronUp
                            } else {
                                IconName::FolderOpen
                            }))
                            .label(if browsing { "Fechar lista" } else { "Trocar pasta" })
                            .ghost()
                            .small()
                            .disabled(self.index.is_none())
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_dest_browser(cx))),
                    ),
            )
            .when(self.index.is_none(), |d| {
                d.child(muted(pal, "Faça um scan da biblioteca para escolher uma pasta."))
            })
            .when(browsing, |d| {
                d.child(muted(
                    pal,
                    "Clique numa pasta para entrar nela. O envio vai para a pasta mostrada acima.",
                ))
                .child(
                    div()
                        .id("dest-folders")
                        .max_h(px(220.))
                        .overflow_y_scroll()
                        .child(h_flex().flex_wrap().gap_2().children(chips)),
                )
                .when(hidden > 0, |d| d.child(muted(pal, format!("e mais {} pasta(s)…", fmt_count(hidden)))))
            })
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(area_chip("area-vis", Area::Videos, "Visível no DLNA (Videos/)", cx))
                    .child(area_chip("area-oc", Area::Arquivo, "Oculto (.Arquivo/)", cx)),
            )
            .child(
                Checkbox::new("fix-names")
                    .checked(up.fix_names)
                    .label("Corrigir nomes de pastas com ( ) [ ] ! … (como em Manutenção)")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_fix_names(cx))),
            )
            .child(
                Checkbox::new("auto-dest")
                    .checked(up.auto_dest)
                    .label(
                        "Usar a pasta do HD com nome parecido (ex.: episódio novo vai para a pasta da série)",
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_auto_dest(cx))),
            )
    }

    fn render_pc_folder(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let up = &self.up;
        let dir = self.settings.watch_dir();
        let dir_label = dir.as_ref().map_or_else(
            || "nenhuma pasta escolhida".to_string(),
            |d| match dirs::home_dir().and_then(|h| d.strip_prefix(h).ok().map(|r| r.display().to_string())) {
                Some(r) if r.is_empty() => "~".into(),
                Some(r) => format!("~/{r}"),
                None => d.display().to_string(),
            },
        );
        let names = self.hd_names();
        let have_index = self.index.is_some();
        let rows: Vec<_> = up
            .pc
            .iter()
            .map(|it| (it, have_index && Self::pc_on_hd(&names, it), self.pc_in_queue(it)))
            .collect();
        let new: Vec<_> = rows.iter().filter(|r| !r.1 && !r.2).collect();
        let shown: Vec<_> = rows.iter().filter(|r| up.pc_show_all || (!r.1 && !r.2)).enumerate().collect();
        let hidden_rows = rows.len() - rows.iter().filter(|r| !r.1 && !r.2).count();

        let mut list = v_flex().rounded_lg().border_1().border_color(pal.outline_variant).overflow_hidden();
        for (n, (it, is_on_hd, queued)) in shown.iter().map(|(n, r)| (*n, *r)) {
            let path = it.path.clone();
            let mut details = Vec::new();
            if it.is_dir {
                details.push(format!("{} vídeo(s)", fmt_count(it.videos)));
            }
            details.push(fmt_bytes(it.size));
            if it.hd_name != it.name {
                details.push(format!("vai como \"{}\"", it.hd_name));
            }
            if !*is_on_hd && !*queued {
                let (area, dest, suggested) = self.dest_for(&it.path);
                if suggested.is_some() {
                    details.push(format!("→ {}/{} (nome parecido)", area.root(), dest));
                }
            }
            list = list.child(
                h_flex()
                    .gap_3()
                    .px_4()
                    .py_2()
                    .when(n > 0, |d| d.border_t_1().border_color(pal.outline_variant))
                    .child(
                        Icon::new(if it.is_dir { IconName::Folder } else { IconName::File })
                            .text_color(pal.on_surface_variant),
                    )
                    .child(
                        v_flex().flex_1().min_w_0().child(div().truncate().child(it.name.clone())).child(
                            div().text_xs().text_color(pal.on_surface_variant).child(details.join(" · ")),
                        ),
                    )
                    .when(*is_on_hd, |d| {
                        d.child(pill(pal.visivel_container, pal.on_visivel_container, "Já no HD"))
                    })
                    .when(*queued, |d| {
                        d.child(pill(pal.primary_container, pal.on_primary_container, "Na fila"))
                    })
                    .when(it.has_mkv && !*is_on_hd && !*queued, |d| {
                        let path = it.path.clone();
                        d.child(
                            Button::new(("pc-subs", n))
                                .icon(Icon::new(Lucide::Captions))
                                .label("Ajustar legendas")
                                .ghost()
                                .small()
                                .tooltip("Deixar a legenda PT-BR como padrão")
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.open_subs(path.clone(), cx)),
                                ),
                        )
                    })
                    .when(!*queued, |d| {
                        d.child(
                            Button::new(("pc-add", n))
                                .icon(IconName::Plus)
                                .label("Pôr na fila")
                                .ghost()
                                .small()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.add_uploads(vec![path.clone()], cx)
                                })),
                        )
                    }),
            );
        }

        card(pal)
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(section_title(pal, "Downloads no PC"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .text_color(pal.on_surface_variant)
                            .child(dir_label),
                    )
                    .child(
                        Button::new("pc-refresh")
                            .icon(IconName::RefreshCw)
                            .ghost()
                            .small()
                            .loading(up.pc_scanning)
                            .tooltip("Ler a pasta de novo")
                            .on_click(cx.listener(|this, _, _, cx| this.scan_pc_folder(cx))),
                    )
                    .child(
                        Button::new("pc-pick")
                            .icon(IconName::FolderOpen)
                            .label("Trocar…")
                            .ghost()
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| this.pick_pc_folder(cx))),
                    )
                    .when(self.settings.watch_dir.is_some(), |d| {
                        d.child(
                            Button::new("pc-default")
                                .label("Usar Vídeos")
                                .ghost()
                                .small()
                                .tooltip("Voltar para a pasta Vídeos do sistema")
                                .on_click(cx.listener(|this, _, _, cx| this.set_pc_folder(None, cx))),
                        )
                    }),
            )
            .children(up.pc_error.clone().map(|e| div().text_sm().text_color(pal.error).child(e)))
            .when(up.pc_error.is_none() && !up.pc_scanning && up.pc.is_empty(), |d| {
                d.child(muted(pal, "Nenhuma pasta com vídeos nem vídeo solto aqui."))
            })
            .when(!up.pc.is_empty(), |d| {
                let summary = if new.is_empty() {
                    "Nada novo: tudo o que está aqui já está no HD ou na fila.".to_string()
                } else {
                    format!("{} item(ns) ainda não estão no HD.", new.len())
                };
                d.child(
                    h_flex()
                        .gap_3()
                        .items_center()
                        .child(muted(pal, summary).flex_1())
                        .when(hidden_rows > 0, |d| {
                            d.child(
                                Checkbox::new("pc-all")
                                    .checked(up.pc_show_all)
                                    .label(format!(
                                        "Mostrar os que já estão no HD ou na fila ({hidden_rows})"
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| this.toggle_pc_show_all(cx))),
                            )
                        })
                        .when(new.len() > 1, |d| {
                            d.child(
                                Button::new("pc-add-all")
                                    .icon(IconName::Plus)
                                    .label(format!("Pôr todos na fila ({})", new.len()))
                                    .outline()
                                    .small()
                                    .on_click(cx.listener(|this, _, _, cx| this.add_new_from_pc(cx))),
                            )
                        }),
                )
                .when(!shown.is_empty(), |d| {
                    d.child(div().id("pc-list").max_h(px(280.)).overflow_y_scroll().child(list))
                })
            })
    }

    fn render_drop_zone(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let dest = format!("{}/{}", self.up.dest_area.root(), self.up.dest_path.join("/"));
        let n_queue = self.up.items.len();
        v_flex()
            .items_center()
            .gap_3()
            .when(n_queue == 0, |d| d.py_8())
            .when(n_queue > 0, |d| d.py_5())
            .rounded_xl()
            .border_2()
            .border_dashed()
            .border_color(pal.outline)
            .bg(pal.surface_lowest)
            .child(Icon::new(Lucide::CloudUpload).large().text_color(pal.primary))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Arraste arquivos ou pastas do PC para cá"))
            .child(muted(
                pal,
                if self.up.auto_dest {
                    format!("Vão para a pasta com nome parecido no HD ou, se não houver, para {dest}")
                } else {
                    format!("Vão para {dest}")
                },
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("pick-files")
                            .icon(Icon::new(Lucide::FilePlus))
                            .label("Escolher arquivos…")
                            .outline()
                            .on_click(cx.listener(|this, _, _, cx| this.pick_uploads(false, cx))),
                    )
                    .child(
                        Button::new("pick-folder")
                            .icon(Icon::new(Lucide::FolderPlus))
                            .label("Escolher pasta…")
                            .outline()
                            .on_click(cx.listener(|this, _, _, cx| this.pick_uploads(true, cx))),
                    ),
            )
    }

    fn render_queue(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let up = &self.up;
        if up.items.is_empty() {
            return card(pal)
                .child(section_title(pal, "Fila"))
                .child(muted(pal, "Nada na fila."))
                .into_any_element();
        }
        let (total, sent) = (up.total_bytes(), up.sent_bytes());
        let mut summary = format!("{} de {}", fmt_bytes(sent), fmt_bytes(total));
        if up.running {
            match (up.speed, up.eta_secs()) {
                (Some(s), Some(eta)) => summary += &format!(" · {} · faltam {}", fmt_speed(s), fmt_eta(eta)),
                _ => summary += " · medindo a velocidade…",
            }
        }
        let (from, to) = self.uploads_projection();
        let limit = self.limit();
        let over = to > limit;
        let has_finished = up.items.iter().any(|i| !i.is_open());
        let open = up.open_items().count();

        let start = if up.running {
            Button::new("up-pause")
                .icon(Icon::new(Lucide::Pause))
                .label(if up.stop_requested { "Parando após o bloco atual…" } else { "Pausar" })
                .outline()
                .disabled(up.stop_requested)
                .on_click(cx.listener(|this, _, _, cx| this.pause_uploads(cx)))
        } else {
            let resume =
                up.items.iter().any(|i| i.state == UpState::Stopped || i.next_file > 0 && i.is_open());
            Button::new("up-start")
                .icon(Icon::new(Lucide::Play))
                .label(if resume { "Continuar envio" } else { "Iniciar envio" })
                .primary()
                .disabled(
                    !up.can_start() || (over && !up.over_limit_ack) || !self.settings.server().is_complete(),
                )
                .on_click(cx.listener(|this, _, _, cx| this.start_uploads(cx)))
        };

        card(pal)
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        section_title(pal, if open > 0 { format!("Fila ({open})") } else { "Fila".into() })
                            .flex_1(),
                    )
                    .when(has_finished, |d| {
                        d.child(
                            Button::new("up-clear")
                                .label("Limpar concluídos")
                                .ghost()
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| this.clear_finished_uploads(cx))),
                        )
                    })
                    .child(start),
            )
            .when(total > 0, |d| {
                d.child(bar(pal, sent as f32 / total.max(1) as f32, pal.primary)).child(muted(pal, summary))
            })
            .when(to > from, |d| {
                let st = limit_state(pal, to, limit);
                d.child(
                    v_flex()
                        .gap_1()
                        .child(div().text_sm().text_color(st.color).child(format!(
                            "Visíveis no DLNA: {} → {} / {}",
                            fmt_count(from),
                            fmt_count(to),
                            fmt_count(limit)
                        )))
                        .when(over, |d| {
                            d.child(
                                Checkbox::new("up-ack")
                                    .checked(up.over_limit_ack)
                                    .label(format!(
                                        "Entendo que vai passar do limite em {} vídeos e o DLNA pode travar.",
                                        fmt_count(to - limit)
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| this.toggle_upload_ack(cx))),
                            )
                        }),
                )
            })
            .child(
                v_flex()
                    .rounded_lg()
                    .border_1()
                    .border_color(pal.outline_variant)
                    .overflow_hidden()
                    .children(
                        up.items
                            .iter()
                            .enumerate()
                            .map(|(n, it)| self.render_up_row(pal, n, it, cx).into_any_element())
                            .collect::<Vec<_>>(),
                    ),
            )
            .into_any_element()
    }

    fn render_up_row(&self, pal: &Pal, n: usize, it: &UpItem, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dir = it.plan.as_ref().is_none_or(|p| p.is_dir);
        let files = it.plan.as_ref().map_or(0, |p| p.files.len());
        let mut details = vec![format!("→ {}", it.dest_label())];
        if let Some(p) = &it.plan {
            if p.is_dir {
                details.push(format!("{} arquivo(s)", fmt_count(files)));
            }
            details.push(fmt_bytes(p.total));
            if !p.renamed.is_empty() {
                details.push(format!("{} nome(s) corrigido(s)", p.renamed.len()));
            }
        }
        let inside = it.contents();
        let contents = (it.is_open() && !inside.is_empty()).then(|| {
            let more = inside.len().saturating_sub(MAX_CONTENTS);
            let names = inside[..inside.len() - more].join(", ");
            if more > 0 { format!("Contém {names} e mais {more}") } else { format!("Contém {names}") }
        });
        let pct = (it.sent() as f32 / it.total().max(1) as f32 * 100.0) as u32;
        let (status, color): (String, gpui::Hsla) = match &it.state {
            UpState::Planning => ("Lendo no PC…".into(), pal.on_surface_variant),
            UpState::Waiting if it.next_file > 0 => (format!("Pausado em {pct}%"), pal.on_surface_variant),
            UpState::Waiting => ("Aguardando".into(), pal.on_surface_variant),
            UpState::Sending => (
                match &it.current {
                    Some(c) if files > 1 => {
                        format!("Enviando {pct}% · {} ({}/{})", c, it.next_file + 1, files)
                    }
                    _ => format!("Enviando {pct}%"),
                },
                pal.primary,
            ),
            UpState::Stopped => (format!("Pausado em {pct}%: continua de onde parou"), pal.parcial),
            UpState::Done if it.already == files && files > 0 => ("Já estava no HD".into(), pal.visivel),
            UpState::Done if it.already > 0 => {
                (format!("Concluído ({} já estava(m) no HD)", it.already), pal.visivel)
            }
            UpState::Done => ("Concluído".into(), pal.visivel),
            UpState::Failed(m) => (m.clone(), pal.error),
        };
        let id = it.id;
        let removable = it.state != UpState::Sending;
        let icon = match it.state {
            UpState::Done => Icon::new(IconName::CircleCheck).text_color(pal.visivel),
            UpState::Failed(_) => Icon::new(IconName::CircleX).text_color(pal.error),
            _ if is_dir => Icon::new(IconName::Folder).text_color(pal.on_surface_variant),
            _ => Icon::new(IconName::File).text_color(pal.on_surface_variant),
        };
        h_flex()
            .gap_3()
            .px_4()
            .py_3()
            .when(n > 0, |d| d.border_t_1().border_color(pal.outline_variant))
            .child(icon)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(it.name.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.on_surface_variant)
                            .truncate()
                            .child(details.join(" · ")),
                    )
                    .children(
                        contents
                            .map(|c| div().text_xs().text_color(pal.on_surface_variant).truncate().child(c)),
                    )
                    .when(
                        matches!(it.state, UpState::Sending | UpState::Stopped)
                            || it.next_file > 0 && it.is_open(),
                        |d| d.child(bar(pal, pct as f32 / 100.0, color)),
                    )
                    .child(div().text_xs().text_color(color).child(status))
                    .children(it.suggested.as_ref().filter(|_| it.is_open()).map(|why| {
                        let id = it.id;
                        let can_change =
                            matches!(it.state, UpState::Waiting | UpState::Planning) && it.next_file == 0;
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(Lucide::Sparkles).xsmall().text_color(pal.primary))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal.primary)
                                    .truncate()
                                    .child(format!("Pasta sugerida pelo nome: {why}")),
                            )
                            .when(can_change, |d| {
                                d.child(
                                    Button::new(("up-chosen", id as usize))
                                        .label("Usar o destino escolhido")
                                        .ghost()
                                        .xsmall()
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| this.use_chosen_dest(id, cx)),
                                        ),
                                )
                            })
                    }))
                    .children(it.errors.iter().take(5).map(|(f, e)| {
                        div()
                            .text_xs()
                            .text_color(pal.error)
                            .truncate()
                            .child(format!("{}: {e}", deco_core::base_name(f)))
                    })),
            )
            .when(
                matches!(it.state, UpState::Waiting | UpState::Stopped)
                    && it.plan.as_ref().is_some_and(|p| p.files.iter().any(|f| is_mkv(&f.rel))),
                |d| {
                    let (src, locked) = (it.src.clone(), self.subs_locked(&it.src));
                    d.child(
                        Button::new(("up-subs", id as usize))
                            .icon(Icon::new(Lucide::Captions))
                            .ghost()
                            .small()
                            .disabled(locked.is_some())
                            .tooltip(locked.unwrap_or("Ajustar legendas: PT-BR como padrão"))
                            .on_click(cx.listener(move |this, _, _, cx| this.open_subs(src.clone(), cx))),
                    )
                },
            )
            .child(
                Button::new(("up-rm", id as usize))
                    .icon(Icon::new(IconName::Close))
                    .ghost()
                    .small()
                    .disabled(!removable)
                    .tooltip(if it.started && it.state != UpState::Done {
                        "Tirar da fila (apaga o .parcial no HD)"
                    } else {
                        "Tirar da fila"
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.remove_upload(id, cx))),
            )
    }
}
