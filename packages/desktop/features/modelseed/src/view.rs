//! Native Rune UI for ModelSeed OpenCode:
//! - Always-visible compact sidebar HUD card (balance, today's spend, Stats & Alice shortcuts)
//! - Compact titlebar chip (works in both Top-Tabs and Side-Tabs layouts)
//! - Modal shell with Sign-In (Google/Yandex/GitHub/Telegram OAuth + Email/Password + 2FA)
//!   and 3-tab Account & API / Usage Stats / Alice AI dashboard.

use opencode_ui::dialog::{DialogSize, TITLE};
use opencode_ui::palette::{Pal, kit};
use opencode_ui::scroller::scroller;
use opencode_ui::widgets::{
    BODY, BODY_MED, DIALOG_CLOSE, Fit, LABEL, badge, button, dialog_window, sized_modal, status_row,
};
use rune::{Cx, El, Key, KeyEvent, TextStyle, Tx, col, el, icon, row, spacer, text};
use rune_kit::{ButtonVariant, TextInput};
use rune_theme_opencode::icons as ic;

use crate::controller;
use crate::i18n::{Lang, copy, format_credits, format_fiat};
use crate::types::{AuthPhase, ModelseedHost, ModelseedTab, OAuthProvider};
use crate::view_tabs;

const SMALL: TextStyle = TextStyle::new(11.5, 450.0).lh(16.0);
const SMALL_BOLD: TextStyle = TextStyle::new(11.5, 580.0).lh(16.0);

/// Compact titlebar chip showing ModelSeed balance (or Sign In) + Alice shortcut.
pub fn titlebar_chip<H: ModelseedHost + 'static>(s: &H, p: &Pal) -> El {
    let st = s.modelseed();
    let lang = Lang::current();
    let c = copy(lang);
    if !st.is_signed_in() {
        return row()
            .key("modelseed-titlebar")
            .gap(6.0)
            .center_y()
            .no_window_drag()
            .child(
                row()
                    .key("ms-tb-signin")
                    .role("button")
                    .px(10.0)
                    .h(24.0)
                    .radius(6.0)
                    .fill(p.layer2)
                    .border(1.0, p.border)
                    .hover(p.hover)
                    .center_y()
                    .gap(6.0)
                    .on_press(|s: &mut H, tx: &mut Tx| {
                        controller::open_modal(s, ModelseedTab::Account, tx);
                    })
                    .child(el().size(6.0, 6.0).radius(3.0).fill(p.accent))
                    .child(text(c.sign_in_btn).font(SMALL_BOLD).color(p.text)),
            );
    }

    let bal_label = match &st.stats {
        Some(stats) => format!(
            "{} · {}",
            format_credits(stats.total_credits, lang),
            format_fiat(stats.total_credits, stats.rub_per_usd, lang)
        ),
        None => c.connected_badge.to_owned(),
    };

    row()
        .key("modelseed-titlebar")
        .gap(4.0)
        .center_y()
        .no_window_drag()
        .child(
            row()
                .key("ms-tb-balance")
                .role("button")
                .px(8.0)
                .h(24.0)
                .radius(6.0)
                .fill(p.layer2)
                .border(1.0, p.border_muted)
                .hover(p.hover)
                .center_y()
                .gap(6.0)
                .on_press(|s: &mut H, tx: &mut Tx| {
                    controller::open_modal(s, ModelseedTab::Stats, tx);
                })
                .child(el().size(6.0, 6.0).radius(3.0).fill(if st.stats_stale { p.warning } else { p.success }))
                .child(text(bal_label).font(SMALL_BOLD).color(p.text)),
        )
        .child(
            row()
                .key("ms-tb-alice")
                .role("button")
                .px(8.0)
                .h(24.0)
                .radius(6.0)
                .fill(p.layer2)
                .border(1.0, p.border_muted)
                .hover(p.hover)
                .center_y()
                .gap(4.0)
                .on_press(|s: &mut H, tx: &mut Tx| {
                    controller::open_modal(s, ModelseedTab::Alice, tx);
                })
                .child(text(c.alice_short).font(SMALL_BOLD).color(p.accent)),
        )
}

/// Persistent sidebar footer card showing live ModelSeed balance, today's spend, and quick actions.
pub fn sidebar_card<H: ModelseedHost + 'static>(s: &H, p: &Pal) -> El {
    let st = s.modelseed();
    let lang = Lang::current();
    let c = copy(lang);

    if !st.is_signed_in() {
        return col()
            .key("modelseed-sidebar-card")
            .w_full()
            .mt(8.0)
            .px(10.0)
            .py(10.0)
            .gap(8.0)
            .radius(8.0)
            .fill(p.layer2)
            .border(1.0, p.border_muted)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(text("ModelSeed").font(LABEL).color(p.text))
                    .child(spacer())
                    .child(badge(p, c.sign_in_short)),
            )
            .child(text(c.subtitle_signed_out).font(SMALL).color(p.muted).w_full().wrap())
            .child(
                button(c.sign_in_btn, ButtonVariant::Contrast)
                    .on_press(|s: &mut H, tx: &mut Tx| {
                        controller::open_modal(s, ModelseedTab::Account, tx);
                    })
                    .build(&kit(p))
                    .key("ms-sb-login"),
            );
    }

    let (bal_main, today_line) = match &st.stats {
        Some(stats) => (
            format!(
                "{} ({})",
                format_credits(stats.total_credits, lang),
                format_fiat(stats.total_credits, stats.rub_per_usd, lang)
            ),
            format!(
                "{}: {} ({})",
                c.today_label,
                format_credits(stats.today_used_credits, lang),
                format_fiat(stats.today_used_credits, stats.rub_per_usd, lang)
            ),
        ),
        None => (c.connected_badge.to_owned(), format!("{}: —", c.today_label)),
    };

    col()
        .key("modelseed-sidebar-card")
        .w_full()
        .mt(8.0)
        .px(10.0)
        .py(10.0)
        .gap(6.0)
        .radius(8.0)
        .fill(p.layer2)
        .border(1.0, p.border_muted)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(el().size(7.0, 7.0).radius(4.0).fill(if st.stats_stale { p.warning } else { p.success }))
                .child(text(st.user.name.clone()).font(LABEL).color(p.text))
                .child(spacer())
                .child(
                    row()
                        .key("ms-sb-account-btn")
                        .role("button")
                        .px(6.0)
                        .py(2.0)
                        .radius(4.0)
                        .hover(p.hover)
                        .on_press(|s: &mut H, tx: &mut Tx| {
                            controller::open_modal(s, ModelseedTab::Account, tx);
                        })
                        .child(text("API").font(SMALL_BOLD).color(p.accent)),
                ),
        )
        .child(text(bal_main).font(BODY_MED).color(p.text).w_full().wrap())
        .child(text(today_line).font(SMALL).color(p.muted).w_full().wrap())
        .child(
            row()
                .w_full()
                .gap(6.0)
                .pt(2.0)
                .child(
                    button(c.stats_short, ButtonVariant::Neutral)
                        .on_press(|s: &mut H, tx: &mut Tx| {
                            controller::open_modal(s, ModelseedTab::Stats, tx);
                        })
                        .build(&kit(p))
                        .key("ms-sb-stats"),
                )
                .child(
                    button(c.alice_short, ButtonVariant::Neutral)
                        .on_press(|s: &mut H, tx: &mut Tx| {
                            controller::open_modal(s, ModelseedTab::Alice, tx);
                        })
                        .build(&kit(p))
                        .key("ms-sb-alice"),
                ),
        )
}

/// Overlay modal key handler (Escape closes modal).
pub fn key<H: ModelseedHost + 'static>(host: &mut H, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !host.modelseed().modal_open {
        return false;
    }
    if ev.key == Key::Escape {
        controller::close_modal(host, tx);
        return true;
    }
    false
}

/// Main ModelSeed modal overlay (`layer::DIALOG`).
pub fn layer<H: ModelseedHost + 'static>(s: &H, p: &Pal, cx: &Cx<H>) -> Vec<El> {
    if !s.modelseed().modal_open {
        return Vec::new();
    }
    let win = dialog_window(cx, s.zoom());
    let lang = Lang::current();
    let c = copy(lang);
    let st = s.modelseed();

    let close_btn = row()
        .key("ms-modal-close")
        .role("button")
        .label(c.close_btn)
        .size(28.0, 28.0)
        .radius(6.0)
        .center()
        .hover(p.hover)
        .on_press(|s: &mut H, tx: &mut Tx| controller::close_modal(s, tx))
        .child(icon(&DIALOG_CLOSE, 16.0).color(p.icon_muted));

    let header = col()
        .w_full()
        .child(
            row()
                .w_full()
                .px(20.0)
                .pt(16.0)
                .pb(12.0)
                .center_y()
                .gap(10.0)
                .child(text(c.title).font(TITLE).color(p.text))
                .children(st.is_signed_in().then(|| badge(p, c.connected_badge)))
                .child(spacer())
                .child(close_btn),
        )
        .child(el().w_full().h(1.0).fill(p.border_muted));

    let body = if !st.is_signed_in() {
        build_auth_view(s, p, lang)
    } else {
        let tabs_bar = col()
            .w_full()
            .child(
                row()
                    .w_full()
                    .px(20.0)
                    .py(10.0)
                    .gap(8.0)
                    .child(tab_button::<H>(p, "ms-tab-account", c.tab_account, st.tab == ModelseedTab::Account, ModelseedTab::Account))
                    .child(tab_button::<H>(p, "ms-tab-stats", c.tab_stats, st.tab == ModelseedTab::Stats, ModelseedTab::Stats))
                    .child(tab_button::<H>(p, "ms-tab-alice", c.tab_alice, st.tab == ModelseedTab::Alice, ModelseedTab::Alice)),
            )
            .child(el().w_full().h(1.0).fill(p.border_muted));

        let content = match st.tab {
            ModelseedTab::Account => view_tabs::account_tab(s, p, lang),
            ModelseedTab::Stats => view_tabs::stats_tab(s, p, lang),
            ModelseedTab::Alice => view_tabs::alice_tab(s, p, lang),
        };

        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(tabs_bar)
            .child(content)
    };

    let card = col()
        .key("modelseed-modal-card")
        .w_full()
        .h_full()
        .fill(p.layer1)
        .radius(12.0)
        .border(1.0, p.border)
        .child(header)
        .child(body)
        .modal_tx(true, |s: &mut H, tx: &mut Tx| controller::close_modal(s, tx));

    let size = if st.is_signed_in() {
        DialogSize::Large
    } else {
        DialogSize::Normal
    };
    sized_modal("modelseed-modal", p, size, Fit::Fixed, win, card)
}

fn tab_button<H: ModelseedHost + 'static>(
    p: &Pal,
    key: &'static str,
    label: &'static str,
    active: bool,
    target: ModelseedTab,
) -> El {
    let variant = if active {
        ButtonVariant::Contrast
    } else {
        ButtonVariant::Neutral
    };
    button(label, variant)
        .on_press(move |s: &mut H, tx: &mut Tx| controller::open_modal(s, target, tx))
        .build(&kit(p))
        .key(key)
}

fn build_auth_view<H: ModelseedHost + 'static>(s: &H, p: &Pal, lang: Lang) -> El {
    let st = s.modelseed();
    let c = copy(lang);

    let mut content = col()
        .w_full()
        .px(20.0)
        .py(20.0)
        .gap(14.0)
        .child(text(c.subtitle_signed_out).font(BODY).color(p.muted).w_full().wrap());

    if let Some(msg) = &st.status_message {
        content = content.child(
            row()
                .w_full()
                .px(10.0)
                .py(10.0)
                .radius(6.0)
                .fill(p.layer2)
                .border(1.0, p.danger)
                .child(
                    text(msg.clone())
                        .font(BODY)
                        .color(p.danger)
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .wrap(),
                ),
        );
    }

    match st.phase {
        AuthPhase::Checking => {
            content = content.child(status_row(p, "ms-auth-checking", c.checking_session));
        }
        AuthPhase::WaitingBrowser(_) => {
            content = content
                .child(status_row(p, "ms-auth-waiting", c.waiting_browser))
                .child(
                    button(c.cancel_browser, ButtonVariant::Neutral)
                        .on_press(|s: &mut H, tx: &mut Tx| {
                            controller::cancel_oauth(s);
                            tx.instant();
                        })
                        .build(&kit(p))
                        .key("ms-oauth-cancel"),
                );
        }
        AuthPhase::Verify2fa => {
            let code_field = TextInput::new(&st.code_input)
                .placeholder(c.code_placeholder)
                .label(c.code_placeholder)
                .width(None)
                .spellcheck(false)
                .selection_style(p.field_selection)
                .on_edit(|s: &mut H| &mut s.modelseed_mut().code_input)
                .on_submit(|s: &mut H, tx: &mut Tx| controller::submit_2fa_code(s, tx))
                .build(&kit(p))
                .key("ms-2fa-field");

            content = content.child(code_field).child(
                button(c.verify_2fa, ButtonVariant::Contrast)
                    .on_press(|s: &mut H, tx: &mut Tx| controller::submit_2fa_code(s, tx))
                    .build(&kit(p))
                    .key("ms-2fa-submit"),
            );
        }
        AuthPhase::SubmittingPassword | AuthPhase::SignedOut | AuthPhase::SignedIn => {
            let busy = st.phase == AuthPhase::SubmittingPassword;
            let oauth_row = row()
                .w_full()
                .gap(8.0)
                .child(
                    button(c.oauth_google, ButtonVariant::Contrast)
                        .icon(&ic::ARROW_UP_RIGHT)
                        .disabled(busy)
                        .on_press(|s: &mut H, tx: &mut Tx| {
                            controller::start_oauth(s, OAuthProvider::Google, tx);
                        })
                        .build(&kit(p))
                        .key("ms-oauth-google"),
                )
                .child(
                    button(c.oauth_yandex, ButtonVariant::Neutral)
                        .disabled(busy)
                        .on_press(|s: &mut H, tx: &mut Tx| {
                            controller::start_oauth(s, OAuthProvider::Yandex, tx);
                        })
                        .build(&kit(p))
                        .key("ms-oauth-yandex"),
                )
                .child(
                    button(c.oauth_github, ButtonVariant::Neutral)
                        .disabled(busy)
                        .on_press(|s: &mut H, tx: &mut Tx| {
                            controller::start_oauth(s, OAuthProvider::Github, tx);
                        })
                        .build(&kit(p))
                        .key("ms-oauth-github"),
                )
                .child(
                    button(c.oauth_telegram, ButtonVariant::Neutral)
                        .disabled(busy)
                        .on_press(|s: &mut H, tx: &mut Tx| {
                            controller::start_oauth(s, OAuthProvider::Telegram, tx);
                        })
                        .build(&kit(p))
                        .key("ms-oauth-telegram"),
                );

            let user_field = TextInput::new(&st.username_input)
                .placeholder(c.email_placeholder)
                .label(c.email_placeholder)
                .width(None)
                .spellcheck(false)
                .selection_style(p.field_selection)
                .on_edit(|s: &mut H| &mut s.modelseed_mut().username_input)
                .build(&kit(p))
                .key("ms-login-user");

            let pass_field = TextInput::new(&st.password_input)
                .placeholder(c.password_placeholder)
                .label(c.password_placeholder)
                .width(None)
                .spellcheck(false)
                .selection_style(p.field_selection)
                .on_edit(|s: &mut H| &mut s.modelseed_mut().password_input)
                .on_submit(|s: &mut H, tx: &mut Tx| controller::submit_password_login(s, tx))
                .build(&kit(p))
                .key("ms-login-pass");

            content = content
                .child(oauth_row)
                .child(text(c.or_password).font(SMALL).color(p.muted).w_full().wrap())
                .child(user_field)
                .child(pass_field)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(
                            button(c.submit_login, ButtonVariant::Contrast)
                                .disabled(busy)
                                .on_press(|s: &mut H, tx: &mut Tx| {
                                    controller::submit_password_login(s, tx);
                                })
                                .build(&kit(p))
                                .key("ms-login-submit"),
                        )
                        .child(
                            button(c.oauth_browser, ButtonVariant::Neutral)
                                .disabled(busy)
                                .on_press(|s: &mut H, tx: &mut Tx| {
                                    controller::start_oauth(s, OAuthProvider::Account, tx);
                                })
                                .build(&kit(p))
                                .key("ms-oauth-fallback"),
                        ),
                );
        }
    }

    scroller("ms-auth-scroll").build::<H>(p, col().w_full().grow(1.0).min_h(0.0), content)
}
