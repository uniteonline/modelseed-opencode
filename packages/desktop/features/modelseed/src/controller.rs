//! State-machine actions, background worker dispatch, and per-frame poll drain.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use rune::{TextEdit, Tx};

use crate::alice_api;
use crate::api;
use crate::config_sync;
use crate::i18n::{Lang, copy, map_error};
use crate::store;
use crate::types::{
    AliceMessage, ApiRouteMode, AuthPhase, ModelseedHost, ModelseedTab, OAuthProvider, OVERLAY_ID,
    RuntimeCredentials, StoredAccount, WorkerEvent,
};

pub use crate::alice_controller::{
    alice_new_chat, alice_refresh_threads, alice_run_action_card, alice_select_thread,
    alice_send_prompt,
};

const REFRESH_INTERVAL_MS: i64 = 45_000;

fn wake(waker: &Option<rune::Waker>) {
    if let Some(w) = waker {
        w();
    }
}

pub(crate) fn send_event(
    tx: &Sender<WorkerEvent>,
    waker: &Option<rune::Waker>,
    event: WorkerEvent,
) {
    tx.send(event).ok();
    wake(waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn spawn_bg(name: &str, job: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().name(name.to_owned()).spawn(job).ok();
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn spawn_bg(_name: &str, _job: impl FnOnce() + Send + 'static) {}

fn hydrate_worker(
    mut account: StoredAccount,
    route_mode: ApiRouteMode,
    tx: Sender<WorkerEvent>,
    waker: Option<rune::Waker>,
) {
    let active_origin = api::resolve_api_origin(route_mode);
    let openai_base = format!("{}/v1", active_origin.trim_end_matches('/'));
    store::set_runtime_credentials(Some(RuntimeCredentials {
        api_key: account.api_key.clone(),
        api_origin: active_origin.clone(),
        openai_base_url: openai_base.clone(),
    }));

    let models = api::fetch_models(&active_origin, &account.api_key).unwrap_or_default();
    let (config_synced, config_path) =
        match config_sync::sync_opencode_config(&account.api_key, &openai_base, &models) {
            Ok((path, _)) => (true, path),
            Err(_) => (false, String::new()),
        };

    match api::fetch_overview_and_stats(&mut account) {
        Ok((user, stats, renewed)) => {
            if renewed {
                store::save_account(&account).ok();
            }
            send_event(
                &tx,
                &waker,
                WorkerEvent::Hydrated {
                    account,
                    user,
                    stats,
                    models,
                    active_api_origin: active_origin,
                    config_synced,
                    config_path,
                },
            );
        }
        Err(err) if err.status == 401 || err.status == 403 => {
            store::clear_account();
            config_sync::clear_opencode_config();
            send_event(
                &tx,
                &waker,
                WorkerEvent::SignedOut {
                    message: Some(err.code),
                },
            );
        }
        Err(_) => {
            send_event(
                &tx,
                &waker,
                WorkerEvent::Hydrated {
                    user: crate::types::UserSummary {
                        id: account.session.user_id,
                        name: "ModelSeed".to_owned(),
                        email: String::new(),
                    },
                    stats: Default::default(),
                    account,
                    models,
                    active_api_origin: active_origin,
                    config_synced,
                    config_path,
                },
            );
        }
    }
}

pub fn init_if_needed(host: &mut dyn ModelseedHost) {
    if host.modelseed().bootstrapped {
        return;
    }
    let settings = store::load_settings();
    let stored = store::load_account();
    let tx = host.modelseed().tx.clone();
    let waker = host.waker();
    let now_ms = host.now_ms();
    let headless = host.is_headless();
    {
        let st = host.modelseed_mut();
        st.bootstrapped = true;
        st.settings = settings.clone();
        st.last_refresh_ms = now_ms;
    }
    if let Some(acc) = stored {
        let st = host.modelseed_mut();
        st.phase = AuthPhase::Checking;
        st.account = Some(acc.clone());
        let mode = settings.route_mode;
        spawn_bg("modelseed-boot", move || hydrate_worker(acc, mode, tx, waker));
    } else {
        let open_welcome = !settings.dismissed_welcome && !headless;
        {
            let st = host.modelseed_mut();
            st.phase = AuthPhase::SignedOut;
            if open_welcome {
                st.modal_open = true;
            }
        }
        if open_welcome {
            host.on_overlay_opened(OVERLAY_ID, None);
        }
    }
}

pub fn open_modal(host: &mut dyn ModelseedHost, tab: ModelseedTab, tx: &mut Tx) {
    init_if_needed(host);
    let was_open = host.modelseed().modal_open;
    let signed_in = host.modelseed().is_signed_in();
    {
        let st = host.modelseed_mut();
        st.modal_open = true;
        st.tab = tab;
    }
    if !was_open {
        let return_focus = tx.focused().map(str::to_owned);
        host.on_overlay_opened(OVERLAY_ID, return_focus);
    }
    if signed_in {
        if tab == ModelseedTab::Alice
            && host.modelseed().alice_threads.is_empty()
            && !host.modelseed().alice_loading_threads
        {
            alice_refresh_threads(host);
        } else if !host.modelseed().refreshing {
            refresh_overview(host);
        }
    }
    tx.instant();
}

pub fn close_modal(host: &mut dyn ModelseedHost, tx: &mut Tx) {
    if !host.modelseed().modal_open {
        return;
    }
    cancel_oauth(host);
    {
        let st = host.modelseed_mut();
        st.modal_open = false;
        if !st.is_signed_in() && !st.settings.dismissed_welcome {
            st.settings.dismissed_welcome = true;
            store::save_settings(&st.settings);
        }
    }
    host.on_overlay_closed(OVERLAY_ID);
    tx.instant();
}

pub fn cancel_oauth(host: &mut dyn ModelseedHost) {
    let st = host.modelseed_mut();
    if let Some(cancel) = st.oauth_cancel.take() {
        cancel.store(true, Ordering::Release);
    }
    if matches!(st.phase, AuthPhase::WaitingBrowser(_)) {
        st.phase = AuthPhase::SignedOut;
    }
}

pub fn start_oauth(host: &mut dyn ModelseedHost, provider: OAuthProvider, tx: &mut Tx) {
    cancel_oauth(host);
    let cancel = Arc::new(AtomicBool::new(false));
    let lang = Lang::current();
    let mode = host.modelseed().settings.route_mode;
    let sender = host.modelseed().tx.clone();
    let waker = host.waker();
    {
        let st = host.modelseed_mut();
        st.phase = AuthPhase::WaitingBrowser(provider);
        st.status_message = None;
        st.oauth_cancel = Some(cancel.clone());
    }
    tx.instant();

    spawn_bg("modelseed-oauth", move || {
        let sender_url = sender.clone();
        let waker_url = waker.clone();
        let result = api::run_browser_oauth(provider, lang, cancel, move |url| {
            send_event(&sender_url, &waker_url, WorkerEvent::BrowserUrlReady { url });
        });
        match result {
            Ok(account) => {
                store::save_account(&account).ok();
                hydrate_worker(account, mode, sender, waker);
            }
            Err(err) if err.code == "cancelled" => {}
            Err(err) => {
                let (msg, fallback) = map_error(&err.code, lang);
                send_event(
                    &sender,
                    &waker,
                    WorkerEvent::AuthFailed {
                        message: msg,
                        allow_browser_fallback: fallback,
                    },
                );
            }
        }
    });
}

pub fn submit_password_login(host: &mut dyn ModelseedHost, tx: &mut Tx) {
    let lang = Lang::current();
    let username = host.modelseed().username_input.text.trim().to_owned();
    let password = host.modelseed().password_input.text.clone();
    if username.is_empty() || password.is_empty() {
        host.modelseed_mut().status_message = Some(copy(lang).err_empty_creds.to_owned());
        tx.instant();
        return;
    }
    cancel_oauth(host);
    let mode = host.modelseed().settings.route_mode;
    let sender = host.modelseed().tx.clone();
    let waker = host.waker();
    {
        let st = host.modelseed_mut();
        st.phase = AuthPhase::SubmittingPassword;
        st.status_message = None;
    }
    tx.instant();

    spawn_bg("modelseed-login", move || {
        match api::password_login(&username, &password) {
            Ok(bundle) => {
                if bundle["require_2fa"].as_bool() == Some(true)
                    && let Some(flow) = bundle["flow_token"].as_str()
                {
                    send_event(
                        &sender,
                        &waker,
                        WorkerEvent::Need2fa {
                            flow_token: flow.to_owned(),
                        },
                    );
                    return;
                }
                match api::authorize_from_bundle(&bundle) {
                    Ok(acc) => {
                        store::save_account(&acc).ok();
                        hydrate_worker(acc, mode, sender, waker);
                    }
                    Err(err) => {
                        let (msg, fb) = map_error(&err.code, lang);
                        send_event(
                            &sender,
                            &waker,
                            WorkerEvent::AuthFailed {
                                message: msg,
                                allow_browser_fallback: fb,
                            },
                        );
                    }
                }
            }
            Err(err) => {
                let (msg, fb) = map_error(&err.code, lang);
                send_event(
                    &sender,
                    &waker,
                    WorkerEvent::AuthFailed {
                        message: msg,
                        allow_browser_fallback: fb,
                    },
                );
            }
        }
    });
}

pub fn submit_2fa_code(host: &mut dyn ModelseedHost, tx: &mut Tx) {
    let lang = Lang::current();
    let Some(flow) = host.modelseed().pending_2fa_flow.clone() else {
        return;
    };
    let code = host.modelseed().code_input.text.trim().to_owned();
    if code.is_empty() {
        host.modelseed_mut().status_message = Some(copy(lang).err_invalid_creds.to_owned());
        tx.instant();
        return;
    }
    let mode = host.modelseed().settings.route_mode;
    let sender = host.modelseed().tx.clone();
    let waker = host.waker();
    host.modelseed_mut().phase = AuthPhase::SubmittingPassword;
    host.modelseed_mut().status_message = None;
    tx.instant();

    spawn_bg("modelseed-2fa", move || {
        match api::verify_2fa(&flow, &code).and_then(|b| api::authorize_from_bundle(&b)) {
            Ok(acc) => {
                store::save_account(&acc).ok();
                hydrate_worker(acc, mode, sender, waker);
            }
            Err(err) => {
                let (msg, fb) = map_error(&err.code, lang);
                send_event(
                    &sender,
                    &waker,
                    WorkerEvent::AuthFailed {
                        message: msg,
                        allow_browser_fallback: fb,
                    },
                );
            }
        }
    });
}

pub fn sign_out(host: &mut dyn ModelseedHost, tx: &mut Tx) {
    cancel_oauth(host);
    let old_account = host.modelseed_mut().account.take();
    {
        let st = host.modelseed_mut();
        st.phase = AuthPhase::SignedOut;
        st.stats = None;
        st.models.clear();
        st.config_synced = false;
        st.alice_threads.clear();
        st.alice_messages.clear();
        st.alice_active_thread = None;
        st.status_message = None;
        st.password_input = TextEdit::new("");
    }
    store::clear_account();
    alice_api::clear_cached_session();
    config_sync::clear_opencode_config();
    if let Some(mut acc) = old_account {
        spawn_bg("modelseed-revoke", move || api::revoke_device(&mut acc));
    }
    tx.instant();
}

pub fn refresh_overview(host: &mut dyn ModelseedHost) {
    let Some(mut acc) = host.modelseed().account.clone() else {
        return;
    };
    if host.modelseed().refreshing {
        return;
    }
    host.modelseed_mut().refreshing = true;
    host.modelseed_mut().last_refresh_ms = host.now_ms();
    let mode = host.modelseed().settings.route_mode;
    let sender = host.modelseed().tx.clone();
    let waker = host.waker();
    let lang = Lang::current();

    spawn_bg("modelseed-refresh", move || {
        let active_origin = api::resolve_api_origin(mode);
        let openai_base = format!("{}/v1", active_origin.trim_end_matches('/'));
        store::set_runtime_credentials(Some(RuntimeCredentials {
            api_key: acc.api_key.clone(),
            api_origin: active_origin.clone(),
            openai_base_url: openai_base.clone(),
        }));
        let models = api::fetch_models(&active_origin, &acc.api_key).unwrap_or_default();
        let (config_synced, config_path) =
            match config_sync::sync_opencode_config(&acc.api_key, &openai_base, &models) {
                Ok((p, _)) => (true, p),
                Err(_) => (false, String::new()),
            };
        match api::fetch_overview_and_stats(&mut acc) {
            Ok((user, stats, renewed)) => {
                if renewed {
                    store::save_account(&acc).ok();
                }
                send_event(
                    &sender,
                    &waker,
                    WorkerEvent::OverviewUpdated {
                        user,
                        stats,
                        models,
                        active_api_origin: active_origin,
                        config_synced,
                        config_path,
                        account_updated: renewed.then_some(acc),
                    },
                );
            }
            Err(err) => {
                let unauth = err.status == 401 || err.status == 403;
                let (msg, _) = map_error(&err.code, lang);
                send_event(
                    &sender,
                    &waker,
                    WorkerEvent::OverviewFailed {
                        unauthorized: unauth,
                        message: msg,
                    },
                );
            }
        }
    });
}

pub fn switch_route(host: &mut dyn ModelseedHost, mode: ApiRouteMode, tx: &mut Tx) {
    {
        let st = host.modelseed_mut();
        st.settings.route_mode = mode;
        store::save_settings(&st.settings);
    }
    refresh_overview(host);
    tx.instant();
}

pub fn sync_config_now(host: &mut dyn ModelseedHost, tx: &mut Tx) {
    let Some(acc) = host.modelseed().account.clone() else {
        return;
    };
    let base = host.modelseed().openai_base_url();
    let models = host.modelseed().models.clone();
    let sender = host.modelseed().tx.clone();
    let waker = host.waker();
    spawn_bg("modelseed-sync-cfg", move || {
        match config_sync::sync_opencode_config(&acc.api_key, &base, &models) {
            Ok((path, count)) => send_event(
                &sender,
                &waker,
                WorkerEvent::ConfigSynced {
                    ok: true,
                    path,
                    model_count: count,
                    error: None,
                },
            ),
            Err(e) => send_event(
                &sender,
                &waker,
                WorkerEvent::ConfigSynced {
                    ok: false,
                    path: String::new(),
                    model_count: 0,
                    error: Some(e),
                },
            ),
        }
    });
    tx.instant();
}

pub fn poll(host: &mut dyn ModelseedHost, tx: &mut Tx) -> bool {
    init_if_needed(host);
    let mut events = Vec::new();
    while let Ok(ev) = host.modelseed().rx.try_recv() {
        events.push(ev);
    }

    let now = host.now_ms();
    if host.modelseed().is_signed_in()
        && !host.modelseed().refreshing
        && now.saturating_sub(host.modelseed().last_refresh_ms) >= REFRESH_INTERVAL_MS
    {
        refresh_overview(host);
    }

    if events.is_empty() {
        return false;
    }

    let lang = Lang::current();
    let c = copy(lang);
    for ev in events {
        match ev {
            WorkerEvent::BrowserUrlReady { url } => host.open_external(&url, tx),
            WorkerEvent::Hydrated {
                account,
                user,
                stats,
                models,
                active_api_origin,
                config_synced,
                config_path,
            } => {
                let st = host.modelseed_mut();
                st.account = Some(account);
                st.user = user;
                st.stats = Some(stats);
                st.stats_stale = false;
                st.models = models;
                st.active_api_origin = active_api_origin;
                st.config_synced = config_synced;
                st.config_path = config_path;
                st.phase = AuthPhase::SignedIn;
                st.refreshing = false;
                st.status_message = None;
                st.pending_2fa_flow = None;
                st.oauth_cancel = None;
                st.password_input = TextEdit::new("");
                st.code_input = TextEdit::new("");
            }
            WorkerEvent::SignedOut { message } => {
                let st = host.modelseed_mut();
                st.account = None;
                st.phase = AuthPhase::SignedOut;
                st.stats = None;
                st.refreshing = false;
                st.config_synced = false;
                st.status_message = message.map(|code| map_error(&code, lang).0);
            }
            WorkerEvent::AuthFailed {
                message,
                allow_browser_fallback,
            } => {
                let st = host.modelseed_mut();
                st.phase = AuthPhase::SignedOut;
                st.status_message = Some(message);
                st.allow_browser_fallback = allow_browser_fallback;
                st.oauth_cancel = None;
            }
            WorkerEvent::Need2fa { flow_token } => {
                let st = host.modelseed_mut();
                st.phase = AuthPhase::Verify2fa;
                st.pending_2fa_flow = Some(flow_token);
                st.status_message = None;
            }
            WorkerEvent::OverviewUpdated {
                user,
                stats,
                models,
                active_api_origin,
                config_synced,
                config_path,
                account_updated,
            } => {
                let st = host.modelseed_mut();
                if let Some(acc) = account_updated {
                    st.account = Some(acc);
                }
                st.user = user;
                st.stats = Some(stats);
                st.stats_stale = false;
                st.refreshing = false;
                if !models.is_empty() {
                    st.models = models;
                }
                st.active_api_origin = active_api_origin;
                st.config_synced = config_synced;
                if !config_path.is_empty() {
                    st.config_path = config_path;
                }
            }
            WorkerEvent::OverviewFailed {
                unauthorized,
                message,
            } => {
                host.modelseed_mut().refreshing = false;
                if unauthorized {
                    store::clear_account();
                    config_sync::clear_opencode_config();
                    let st = host.modelseed_mut();
                    st.account = None;
                    st.phase = AuthPhase::SignedOut;
                    st.status_message = Some(message);
                } else {
                    host.modelseed_mut().stats_stale = true;
                }
            }
            WorkerEvent::ConfigSynced {
                ok,
                path,
                model_count,
                error,
            } => {
                let st = host.modelseed_mut();
                st.config_synced = ok;
                if !path.is_empty() {
                    st.config_path = path.clone();
                }
                if ok {
                    host.toast_succeed(
                        c.title.to_owned(),
                        format!("{}: {model_count} ({path})", c.synced_models),
                    );
                } else if let Some(err) = error {
                    host.toast_fail(c.title.to_owned(), err);
                }
            }
            WorkerEvent::AliceThreadsLoaded {
                enabled,
                support_email,
                threads,
                error,
            } => {
                let st = host.modelseed_mut();
                st.alice_loading_threads = false;
                st.alice_enabled = enabled;
                st.alice_support_email = support_email;
                st.alice_threads = threads;
                st.alice_error = error;
            }
            WorkerEvent::AliceThreadOpened {
                thread_id,
                messages,
                error,
            } => {
                let st = host.modelseed_mut();
                st.alice_active_thread = Some(thread_id);
                st.alice_messages = messages;
                st.alice_error = error;
            }
            WorkerEvent::AliceReplied {
                thread_id,
                reply,
                action_cards,
                error,
            } => {
                let st = host.modelseed_mut();
                st.alice_sending = false;
                if !thread_id.is_empty() {
                    st.alice_active_thread = Some(thread_id);
                }
                if let Some(err) = error {
                    st.alice_error = Some(err);
                } else {
                    st.alice_messages.push(AliceMessage {
                        id: format!("a-{}", st.alice_messages.len()),
                        role: "assistant".to_owned(),
                        content: reply,
                        action_cards,
                    });
                }
            }
            WorkerEvent::AliceKeyCreated {
                card_id,
                key,
                error,
            } => {
                if let Some(k) = key {
                    tx.copy(k.clone());
                    let masked = crate::types::mask_key(&k);
                    for m in &mut host.modelseed_mut().alice_messages {
                        for card in &mut m.action_cards {
                            if card.card_id == card_id {
                                card.done_note = Some(format!("Created & copied: {masked}"));
                            }
                        }
                    }
                    host.toast_succeed(
                        c.title.to_owned(),
                        format!("{} ({masked})", c.copied_toast),
                    );
                } else if let Some(err) = error {
                    host.toast_fail(c.title.to_owned(), err);
                }
            }
            WorkerEvent::AliceDiagnosticDone { card_id, report } => {
                for m in &mut host.modelseed_mut().alice_messages {
                    for card in &mut m.action_cards {
                        if card.card_id == card_id {
                            card.done_note = Some("Diagnostics complete".to_owned());
                        }
                    }
                }
                alice_send_prompt(host, Some(report), tx);
            }
        }
    }
    true
}
