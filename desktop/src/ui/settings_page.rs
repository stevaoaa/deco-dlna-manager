//! Configurações: servidor SMB, limite do DLNA e aparência.

use super::widgets::*;
use crate::app::AppView;
use crate::theme::{Pal, ThemePref};
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputState};
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex, v_flex};

impl AppView {
    pub(super) fn render_settings(&self, pal: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let testing = self.conn_test.as_ref().is_some_and(|t| t.running);
        let field = |label: &str, hint: Option<&str>, state: &Entity<InputState>, mask: bool| {
            let mut input = Input::new(state);
            if mask {
                input = input.mask_toggle();
            }
            v_flex()
                .gap_1()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label.to_string()))
                .child(input)
                .children(
                    hint.map(|h| div().text_xs().text_color(pal.on_surface_variant).child(h.to_string())),
                )
        };
        let theme_chip = |id: &'static str,
                          label: &'static str,
                          icon: IconName,
                          pref: ThemePref,
                          cx: &mut Context<Self>| {
            let on = self.settings.theme == pref;
            h_flex()
                .id(id)
                .gap_2()
                .px_4()
                .py_2()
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
                .child(Icon::new(icon).small())
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| this.set_theme(pref, window, cx)))
        };

        div().id("settings").size_full().overflow_y_scroll().child(
            v_flex()
                .max_w(px(640.))
                .px_6()
                .py_5()
                .gap_5()
                .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child("Configurações"))
                .child(
                    v_flex()
                        .gap_2()
                        .child(section_title(pal, "Servidor SMB do Deco"))
                        .child(
                            card(pal)
                                .gap_4()
                                .child(field("IP do Deco principal", Some("Aceita host:porta"), &self.form.host, false))
                                .child(field("Compartilhamento do HD USB", None, &self.form.share, false))
                                .child(
                                    h_flex()
                                        .gap_3()
                                        .items_start()
                                        .child(div().flex_1().child(field("Usuário", None, &self.form.user, false)))
                                        .child(div().flex_1().child(field("Senha", None, &self.form.password, true))),
                                )
                                .child(muted(
                                    pal,
                                    "A senha fica só neste computador, no chaveiro do sistema. Nunca vai para o build nem para o repositório.",
                                ))
                                .children(self.settings.keyring_error.clone().map(|e| {
                                    div().text_xs().text_color(pal.error).child(format!("Chaveiro indisponível: {e}"))
                                })),
                        ),
                )
                .child(
                    v_flex().gap_2().child(section_title(pal, "Limite do DLNA")).child(
                        card(pal).child(field(
                            "Máximo de vídeos visíveis",
                            Some("O indexador do Deco trava acima de ~5.600 vídeos em Videos/. O app avisa a partir de 80%."),
                            &self.form.max,
                            false,
                        )),
                    ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("test")
                                .icon(IconName::Network)
                                .label("Testar conexão")
                                .outline()
                                .loading(testing)
                                .disabled(testing)
                                .on_click(cx.listener(|this, _, _, cx| this.test_connection(cx))),
                        )
                        .child(
                            Button::new("save")
                                .label("Salvar")
                                .primary()
                                .disabled(self.busy())
                                .on_click(cx.listener(|this, _, _, cx| this.save_settings(cx))),
                        ),
                )
                .children(self.conn_test.as_ref().filter(|t| !t.running).map(|t| {
                    let (bg, fg, icon) = if t.ok {
                        (pal.visivel_container, pal.on_visivel_container, IconName::CircleCheck)
                    } else {
                        (pal.error_container, pal.on_error_container, IconName::CircleX)
                    };
                    h_flex()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .bg(bg)
                        .text_color(fg)
                        .child(Icon::new(icon).small())
                        .child(div().text_sm().child(t.message.clone()))
                }))
                .child(
                    v_flex().gap_2().child(section_title(pal, "Aparência")).child(
                        h_flex()
                            .gap_2()
                            .child(theme_chip("t-sys", "Sistema", IconName::LayoutDashboard, ThemePref::System, cx))
                            .child(theme_chip("t-light", "Claro", IconName::Sun, ThemePref::Light, cx))
                            .child(theme_chip("t-dark", "Escuro", IconName::Moon, ThemePref::Dark, cx)),
                    ),
                ),
        )
    }
}
