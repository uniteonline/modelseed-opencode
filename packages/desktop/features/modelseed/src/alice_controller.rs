//! Alice AI support assistant actions (thread loading, chat, action cards, diagnostics).

use rune::{TextEdit, Tx};

use crate::alice_api;
use crate::controller::{send_event, spawn_bg};
use crate::i18n::Lang;
use crate::types::{AliceActionCard, AliceMessage, CONSOLE_ORIGIN, ModelseedHost, WorkerEvent};

pub fn alice_refresh_threads(host: &mut dyn ModelseedHost) {
    let Some(mut acc) = host.modelseed().account.clone() else {
        return;
    };
    host.modelseed_mut().alice_loading_threads = true;
    host.modelseed_mut().alice_error = None;
    let sender = host.modelseed().tx.clone();
    let waker = host.waker();
    spawn_bg("modelseed-alice-threads", move || {
        match alice_api::load_threads(&mut acc) {
            Ok((enabled, support_email, threads)) => send_event(
                &sender,
                &waker,
                WorkerEvent::AliceThreadsLoaded {
                    enabled,
                    support_email,
                    threads,
                    error: None,
                },
            ),
            Err(err) => send_event(
                &sender,
                &waker,
                WorkerEvent::AliceThreadsLoaded {
                    enabled: true,
                    support_email: "admin@modelseed.dev".to_owned(),
                    threads: Vec::new(),
                    error: Some(err.code),
                },
            ),
        }
    });
}

pub fn alice_select_thread(host: &mut dyn ModelseedHost, thread_id: String, tx: &mut Tx) {
    let Some(mut acc) = host.modelseed().account.clone() else {
        return;
    };
    host.modelseed_mut().alice_active_thread = Some(thread_id.clone());
    host.modelseed_mut().alice_error = None;
    let sender = host.modelseed().tx.clone();
    let waker = host.waker();
    tx.instant();
    spawn_bg("modelseed-alice-open", move || {
        match alice_api::open_thread(&mut acc, &thread_id) {
            Ok(messages) => send_event(
                &sender,
                &waker,
                WorkerEvent::AliceThreadOpened {
                    thread_id,
                    messages,
                    error: None,
                },
            ),
            Err(err) => send_event(
                &sender,
                &waker,
                WorkerEvent::AliceThreadOpened {
                    thread_id,
                    messages: Vec::new(),
                    error: Some(err.code),
                },
            ),
        }
    });
}

pub fn alice_new_chat(host: &mut dyn ModelseedHost, tx: &mut Tx) {
    let st = host.modelseed_mut();
    st.alice_active_thread = None;
    st.alice_messages.clear();
    st.alice_error = None;
    tx.instant();
}

pub fn alice_send_prompt(host: &mut dyn ModelseedHost, custom_text: Option<String>, tx: &mut Tx) {
    let Some(mut acc) = host.modelseed().account.clone() else {
        return;
    };
    if host.modelseed().alice_sending {
        return;
    }
    let text = custom_text
        .unwrap_or_else(|| host.modelseed().alice_input.text.trim().to_owned());
    if text.is_empty() {
        return;
    }
    let lang = Lang::current();
    let thread_id = host.modelseed().alice_active_thread.clone();
    let include_diag = host.modelseed().alice_include_diag;
    let diag = include_diag.then(|| {
        alice_api::build_redacted_diagnostics(
            lang,
            host.app_version(),
            &host.modelseed().active_api_origin,
            host.modelseed().settings.route_mode.as_str(),
            host.modelseed().models.len(),
            host.modelseed().config_synced,
        )
    });
    {
        let st = host.modelseed_mut();
        st.alice_sending = true;
        st.alice_error = None;
        st.alice_input = TextEdit::new("");
        st.alice_messages.push(AliceMessage {
            id: format!("u-{}", st.alice_messages.len()),
            role: "user".to_owned(),
            content: text.clone(),
            action_cards: Vec::new(),
        });
    }
    let sender = host.modelseed().tx.clone();
    let waker = host.waker();
    tx.instant();

    spawn_bg("modelseed-alice-send", move || {
        match alice_api::send_message(
            &mut acc,
            &text,
            thread_id.as_deref(),
            lang,
            diag.as_deref(),
        ) {
            Ok((tid, reply, action_cards)) => send_event(
                &sender,
                &waker,
                WorkerEvent::AliceReplied {
                    thread_id: tid,
                    reply,
                    action_cards,
                    error: None,
                },
            ),
            Err(err) => send_event(
                &sender,
                &waker,
                WorkerEvent::AliceReplied {
                    thread_id: thread_id.unwrap_or_default(),
                    reply: String::new(),
                    action_cards: Vec::new(),
                    error: Some(err.code),
                },
            ),
        }
    });
}

pub fn alice_run_action_card(host: &mut dyn ModelseedHost, card: AliceActionCard, tx: &mut Tx) {
    match card.card_type.as_str() {
        "payment_link" => {
            if let Some(url) = card.checkout_url.as_deref()
                && url.starts_with("https://")
            {
                host.open_external(url, tx);
            }
        }
        "create_api_key" => {
            let Some(mut acc) = host.modelseed().account.clone() else {
                return;
            };
            let sender = host.modelseed().tx.clone();
            let waker = host.waker();
            spawn_bg("modelseed-alice-key", move || {
                let name = card.key_name.as_deref().unwrap_or("ModelSeed OpenCode");
                match alice_api::create_api_key(
                    &mut acc,
                    name,
                    card.unlimited_quota,
                    card.limit_usd,
                    card.ttl_days,
                    &card.models,
                ) {
                    Ok(key) => send_event(
                        &sender,
                        &waker,
                        WorkerEvent::AliceKeyCreated {
                            card_id: card.card_id,
                            key: Some(key),
                            error: None,
                        },
                    ),
                    Err(e) => send_event(
                        &sender,
                        &waker,
                        WorkerEvent::AliceKeyCreated {
                            card_id: card.card_id,
                            key: None,
                            error: Some(e.code),
                        },
                    ),
                }
            });
        }
        "run_diagnostic" | "client_doctor" => {
            let lang = Lang::current();
            let ver = host.app_version().to_owned();
            let origin = host.modelseed().active_api_origin.clone();
            let mode = host.modelseed().settings.route_mode.as_str().to_owned();
            let model_count = host.modelseed().models.len();
            let synced = host.modelseed().config_synced;
            let sender = host.modelseed().tx.clone();
            let waker = host.waker();
            spawn_bg("modelseed-alice-diag", move || {
                let report = alice_api::run_network_diagnostic(
                    lang,
                    &ver,
                    &origin,
                    &mode,
                    model_count,
                    synced,
                );
                send_event(
                    &sender,
                    &waker,
                    WorkerEvent::AliceDiagnosticDone {
                        card_id: card.card_id,
                        report,
                    },
                );
            });
        }
        _ => {
            host.open_external(&format!("{CONSOLE_ORIGIN}/wallet"), tx);
        }
    }
}
