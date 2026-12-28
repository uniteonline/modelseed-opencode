//! Modal tab views for signed-in ModelSeed users:
//! - Account & API (balance, today's spend, API key/Base URL copy, route selector, opencode.json sync)
//! - Usage Stats (KPI tiles, 7-day model calls/tokens/spend breakdown, cache hit rate)
//! - Alice AI Support (thread history, chat transcript, interactive action cards, redacted diagnostics)

use opencode_ui::palette::{Pal, kit};
use opencode_ui::scroller::scroller;
use opencode_ui::widgets::{BODY, BODY_MED, LABEL, badge, button, status_row};
use rune::{El, TextStyle, Tx, col, el, row, spacer, text};
use rune_kit::{ButtonVariant, TextInput};

use crate::controller;
use crate::i18n::{Lang, copy, format_compact_count, format_credits, format_fiat};
use crate::types::{ApiRouteMode, CONSOLE_ORIGIN, ModelseedHost};

const SMALL: TextStyle = TextStyle::new(11.5, 450.0).lh(16.0);
const METRIC: TextStyle = TextStyle::new(18.0, 620.0).lh(24.0);
const MONO: TextStyle = TextStyle::new(12.0, 450.0).mono().lh(17.0);

fn kpi_card(p: &Pal, key: &'static str, title: &str, primary: String, sub: String) -> El {
    col()
        .key(key)
        .grow(1.0)
        .px(12.0)
        .py(12.0)
        .gap(4.0)
        .radius(8.0)
        .fill(p.layer2)
        .border(1.0, p.border_muted)
        .child(text(title.to_owned()).font(SMALL).color(p.muted))
        .child(text(primary).font(METRIC).color(p.text))
        .child(text(sub).font(SMALL).color(p.muted))
}

pub fn account_tab<H: ModelseedHost + 'static>(s: &H, p: &Pal, lang: Lang) -> El {
    let st = s.modelseed();
    let c = copy(lang);
    let base_url = st.openai_base_url();
    let masked_key = st.masked_api_key();

    let (bal_str, bal_fiat, today_str, today_sub) = match &st.stats {
        Some(stats) => (
            format_credits(stats.total_credits, lang),
            format_fiat(stats.total_credits, stats.rub_per_usd, lang),
            format_credits(stats.today_used_credits, lang),
            format!(
                "{} · {} req",
                format_fiat(stats.today_used_credits, stats.rub_per_usd, lang),
                stats.today_requests
            ),
        ),
        None => ("—".to_owned(), "".to_owned(), "—".to_owned(), "".to_owned()),
    };

    let route_row = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(c.route_label).font(LABEL).color(p.text))
        .child(spacer())
        .child(route_btn::<H>(p, "ms-route-auto", c.route_auto, st.settings.route_mode == ApiRouteMode::Auto, ApiRouteMode::Auto))
        .child(route_btn::<H>(p, "ms-route-global", c.route_global, st.settings.route_mode == ApiRouteMode::Global, ApiRouteMode::Global))
        .child(route_btn::<H>(p, "ms-route-ru", c.route_ru, st.settings.route_mode == ApiRouteMode::Ru, ApiRouteMode::Ru));

    let base_copy = base_url.clone();
    let key_row = col()
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(10.0)
        .radius(8.0)
        .fill(p.layer2)
        .border(1.0, p.border_muted)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(text(c.api_key_label).font(LABEL).color(p.muted))
                .child(text(masked_key).font(MONO).color(p.text))
                .child(spacer())
                .child(
                    button(c.copy_btn, ButtonVariant::Neutral)
                        .on_press(move |s: &mut H, tx: &mut Tx| {
                            if let Some(acc) = &s.modelseed().account {
                                tx.copy(acc.api_key.clone());
                                let cc = copy(Lang::current());
                                s.toast_succeed(cc.title.to_owned(), cc.copied_toast.to_owned());
                            }
                        })
                        .build(&kit(p))
                        .key("ms-copy-key"),
                ),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(text(c.base_url_label).font(LABEL).color(p.muted))
                .child(text(base_url).font(MONO).color(p.text))
                .child(spacer())
                .child(
                    button(c.copy_btn, ButtonVariant::Neutral)
                        .on_press(move |s: &mut H, tx: &mut Tx| {
                            tx.copy(base_copy.clone());
                            let cc = copy(Lang::current());
                            s.toast_succeed(cc.title.to_owned(), cc.copied_toast.to_owned());
                        })
                        .build(&kit(p))
                        .key("ms-copy-url"),
                ),
        )
        .child(route_row)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    text(format!(
                        "{}: {} · {}: {}",
                        c.synced_models,
                        st.models.len(),
                        c.config_path_label,
                        if st.config_path.is_empty() { "opencode.json" } else { &st.config_path }
                    ))
                    .font(SMALL)
                    .color(p.muted)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .wrap_anywhere(),
                ),
        );

    let actions = row()
        .w_full()
        .gap(8.0)
        .child(
            button(c.sync_now, ButtonVariant::Contrast)
                .on_press(|s: &mut H, tx: &mut Tx| controller::sync_config_now(s, tx))
                .build(&kit(p))
                .key("ms-sync-now"),
        )
        .child(
            button(c.refresh_btn, ButtonVariant::Neutral)
                .disabled(st.refreshing)
                .on_press(|s: &mut H, tx: &mut Tx| {
                    controller::refresh_overview(s);
                    tx.instant();
                })
                .build(&kit(p))
                .key("ms-refresh"),
        )
        .child(
            button(c.top_up_btn, ButtonVariant::Neutral)
                .on_press(|s: &mut H, tx: &mut Tx| {
                    s.open_external(&format!("{CONSOLE_ORIGIN}/wallet"), tx);
                })
                .build(&kit(p))
                .key("ms-topup"),
        )
        .child(
            button(c.console_btn, ButtonVariant::Neutral)
                .on_press(|s: &mut H, tx: &mut Tx| {
                    s.open_external(CONSOLE_ORIGIN, tx);
                })
                .build(&kit(p))
                .key("ms-console"),
        )
        .child(spacer())
        .child(
            button(c.sign_out_btn, ButtonVariant::Neutral)
                .on_press(|s: &mut H, tx: &mut Tx| controller::sign_out(s, tx))
                .build(&kit(p))
                .key("ms-signout"),
        );

    let inner = col()
        .w_full()
        .px(20.0)
        .py(20.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .child(text(st.user.name.clone()).font(BODY_MED).color(p.text))
                .children((!st.user.email.is_empty()).then(|| text(st.user.email.clone()).font(SMALL).color(p.muted)))
                .child(spacer())
                .child(badge(p, if st.stats_stale { c.offline_badge } else { c.connected_badge })),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(kpi_card(p, "ms-kpi-bal", c.balance_label, bal_str, bal_fiat))
                .child(kpi_card(p, "ms-kpi-today", c.today_label, today_str, today_sub)),
        )
        .child(key_row)
        .child(actions);
    scroller("ms-account-scroll").build::<H>(p, col().w_full().grow(1.0).min_h(0.0), inner)
}

fn route_btn<H: ModelseedHost + 'static>(
    p: &Pal,
    key: &'static str,
    label: &'static str,
    active: bool,
    mode: ApiRouteMode,
) -> El {
    let variant = if active {
        ButtonVariant::Contrast
    } else {
        ButtonVariant::Neutral
    };
    button(label, variant)
        .on_press(move |s: &mut H, tx: &mut Tx| controller::switch_route(s, mode, tx))
        .build(&kit(p))
        .key(key)
}

pub fn stats_tab<H: ModelseedHost + 'static>(s: &H, p: &Pal, lang: Lang) -> El {
    let st = s.modelseed();
    let c = copy(lang);
    let Some(stats) = &st.stats else {
        return col()
            .w_full()
            .grow(1.0)
            .px(20.0)
        .py(20.0)
            .child(status_row(p, "ms-stats-loading", c.checking_session));
    };

    let cache_text = match stats.cache_hit_pct {
        Some(pct) => format!("{pct:.1}%"),
        None => "—".to_owned(),
    };
    let cache_sub = format!("{} cached tok", format_compact_count(stats.cache_read_tokens_7d));

    let kpi_grid = row()
        .w_full()
        .gap(10.0)
        .child(kpi_card(
            p,
            "ms-st-bal",
            c.balance_label,
            format_credits(stats.total_credits, lang),
            format_fiat(stats.total_credits, stats.rub_per_usd, lang),
        ))
        .child(kpi_card(
            p,
            "ms-st-today",
            c.today_label,
            format_credits(stats.today_used_credits, lang),
            format!(
                "{} · {} req",
                format_fiat(stats.today_used_credits, stats.rub_per_usd, lang),
                stats.today_requests
            ),
        ))
        .child(kpi_card(
            p,
            "ms-st-calls",
            c.calls_7d_label,
            format_compact_count(stats.calls_7d),
            format!("{} tok", format_compact_count(stats.tokens_7d)),
        ))
        .child(kpi_card(p, "ms-st-cache", c.cache_hit_label, cache_text, cache_sub));

    let mut table = col()
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(8.0)
        .radius(8.0)
        .fill(p.layer2)
        .border(1.0, p.border_muted)
        .child(
            row()
                .w_full()
                .center_y()
                .child(text(c.top_models_title).font(LABEL).color(p.text))
                .child(spacer())
                .child(
                    button(c.refresh_btn, ButtonVariant::Neutral)
                        .disabled(st.refreshing)
                        .on_press(|s: &mut H, tx: &mut Tx| {
                            controller::refresh_overview(s);
                            tx.instant();
                        })
                        .build(&kit(p))
                        .key("ms-st-refresh"),
                ),
        );

    if stats.models_7d.is_empty() {
        table = table.child(text(c.no_usage_yet).font(BODY).color(p.muted).w_full().wrap());
    } else {
        for (idx, row_item) in stats.models_7d.iter().take(12).enumerate() {
            table = table.child(
                row()
                    .key(format!("ms-m-row-{idx}"))
                    .w_full()
                    .py(6.0)
                    .px(8.0)
                    .radius(6.0)
                    .fill(p.layer1)
                    .center_y()
                    .gap(10.0)
                    .child(text(row_item.model_name.clone()).font(MONO).color(p.text))
                    .child(spacer())
                    .child(
                        text(format!("{} req", format_compact_count(row_item.calls)))
                            .font(SMALL)
                            .color(p.muted),
                    )
                    .child(
                        text(format!("{} tok", format_compact_count(row_item.tokens)))
                            .font(SMALL)
                            .color(p.muted),
                    )
                    .child(
                        text(format!(
                            "{} ({})",
                            format_credits(row_item.credits, lang),
                            format_fiat(row_item.credits, stats.rub_per_usd, lang)
                        ))
                        .font(LABEL)
                        .color(p.accent),
                    ),
            );
        }
    }

    let inner = col()
        .w_full()
        .px(20.0)
        .py(20.0)
        .gap(14.0)
        .child(kpi_grid)
        .child(table);
    scroller("ms-stats-scroll").build::<H>(p, col().w_full().grow(1.0).min_h(0.0), inner)
}

pub fn alice_tab<H: ModelseedHost + 'static>(s: &H, p: &Pal, lang: Lang) -> El {
    let st = s.modelseed();
    let c = copy(lang);

    let mut thread_bar = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(text(c.alice_title).font(LABEL).color(p.text))
        .child(spacer())
        .child(
            button(c.alice_new_chat, ButtonVariant::Neutral)
                .on_press(|s: &mut H, tx: &mut Tx| controller::alice_new_chat(s, tx))
                .build(&kit(p))
                .key("ms-alice-new"),
        );

    for (idx, th) in st.alice_threads.iter().take(3).enumerate() {
        let tid = th.id.clone();
        let active = st.alice_active_thread.as_deref() == Some(th.id.as_str());
        let short_title: String = th.title.chars().take(18).collect();
        thread_bar = thread_bar.child(
            button(
                short_title,
                if active { ButtonVariant::Contrast } else { ButtonVariant::Neutral },
            )
            .on_press(move |s: &mut H, tx: &mut Tx| controller::alice_select_thread(s, tid.clone(), tx))
            .build(&kit(p))
            .key(format!("ms-alice-th-{idx}")),
        );
    }

    let mut transcript = col()
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(10.0);

    if st.alice_messages.is_empty() {
        transcript = transcript.child(text(c.alice_empty).font(BODY).color(p.muted).w_full().wrap());
    } else {
        for (idx, msg) in st.alice_messages.iter().enumerate() {
            let is_user = msg.role == "user";
            let mut bubble = col()
                .key(format!("ms-alice-msg-{idx}"))
                .w_full()
                .px(10.0)
                .py(10.0)
                .gap(6.0)
                .radius(8.0)
                .fill(p.layer1)
                .border(1.0, if is_user { p.accent } else { p.border_muted })
                .child(
                    text(if is_user { st.user.name.clone() } else { "Alice".to_owned() })
                        .font(SMALL)
                        .color(if is_user { p.accent } else { p.muted }),
                )
                .child(text(msg.content.clone()).font(BODY).color(p.text).w_full().wrap());

            for (cidx, card) in msg.action_cards.iter().enumerate() {
                let card_clone = card.clone();
                let btn_label = match card.card_type.as_str() {
                    "payment_link" => c.alice_open_payment,
                    "create_api_key" => c.alice_create_key,
                    "run_diagnostic" | "client_doctor" => c.alice_run_diag,
                    _ => c.console_btn,
                };
                let caption = if !card.summary.is_empty() {
                    card.summary.clone()
                } else if !card.label.is_empty() {
                    card.label.clone()
                } else {
                    btn_label.to_owned()
                };
                let mut card_box = row()
                    .key(format!("ms-alice-card-{idx}-{cidx}"))
                    .w_full()
                    .px(8.0)
                    .py(8.0)
                    .gap(8.0)
                    .radius(6.0)
                    .fill(p.layer2)
                    .border(1.0, p.border)
                    .center_y()
                    .child(
                        text(caption)
                            .font(SMALL)
                            .color(p.text)
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .wrap(),
                    )
                    .child(spacer());
                if let Some(done) = &card.done_note {
                    card_box = card_box.child(text(done.clone()).font(SMALL).color(p.success));
                } else {
                    card_box = card_box.child(
                        button(btn_label, ButtonVariant::Contrast)
                            .on_press(move |s: &mut H, tx: &mut Tx| {
                                controller::alice_run_action_card(s, card_clone.clone(), tx);
                            })
                            .build(&kit(p))
                            .key(format!("ms-alice-act-{idx}-{cidx}")),
                    );
                }
                bubble = bubble.child(card_box);
            }
            transcript = transcript.child(bubble);
        }
    }

    if st.alice_sending {
        transcript = transcript.child(status_row(p, "ms-alice-sending", c.alice_thinking));
    }
    if let Some(err) = &st.alice_error {
        transcript = transcript.child(text(err.clone()).font(SMALL).color(p.danger).w_full().wrap());
    }

    let diag_toggle = row()
        .key("ms-alice-diag-toggle")
        .role("button")
        .gap(6.0)
        .center_y()
        .px(6.0)
        .py(3.0)
        .radius(5.0)
        .hover(p.hover)
        .on_press(|s: &mut H, tx: &mut Tx| {
            let st = s.modelseed_mut();
            st.alice_include_diag = !st.alice_include_diag;
            tx.instant();
        })
        .child(
            text(if st.alice_include_diag { "[x]" } else { "[ ]" })
                .font(MONO)
                .color(if st.alice_include_diag { p.accent } else { p.muted }),
        )
        .child(text(c.alice_attach_diag).font(SMALL).color(p.muted));

    let input = TextInput::new(&st.alice_input)
        .placeholder(c.alice_placeholder)
        .width(None)
        .spellcheck(false)
        .selection_style(p.field_selection)
        .on_edit(|s: &mut H| &mut s.modelseed_mut().alice_input)
        .on_submit(|s: &mut H, tx: &mut Tx| controller::alice_send_prompt(s, None, tx))
        .build(&kit(p))
        .key("ms-alice-input");

    let composer = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(el().grow(1.0).shrink().min_w(0.0).child(input))
        .child(
            button(c.alice_send, ButtonVariant::Contrast)
                .disabled(st.alice_sending)
                .on_press(|s: &mut H, tx: &mut Tx| controller::alice_send_prompt(s, None, tx))
                .build(&kit(p))
                .key("ms-alice-send"),
        );

    let transcript_box = scroller("ms-alice-scroll").build::<H>(
        p,
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .radius(8.0)
            .fill(p.layer2)
            .border(1.0, p.border_muted),
        transcript,
    );

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(20.0)
        .py(20.0)
        .gap(10.0)
        .child(thread_bar)
        .child(transcript_box)
        .child(diag_toggle)
        .child(composer)
}
