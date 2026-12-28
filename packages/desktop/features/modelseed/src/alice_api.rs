//! Native Rust Alice AI support client (`/api/support-assistant/{status,threads,chat}`),
//! action-card execution (API key creation, redacted network & OpenCode diagnostics).

use std::sync::Mutex;

use crate::i18n::Lang;
use crate::types::{
    AliceActionCard, AliceMessage, AliceThreadSummary, CONSOLE_ORIGIN, GLOBAL_API_ORIGIN,
    RU_API_ORIGIN, StoredAccount,
};

static ALICE_SESSION_TOKEN: Mutex<Option<String>> = Mutex::new(None);

pub fn clear_cached_session() {
    if let Ok(mut g) = ALICE_SESSION_TOKEN.lock() {
        *g = None;
    }
}

fn cache_token(tok: Option<&str>) {
    if let Some(t) = tok.filter(|s| !s.trim().is_empty())
        && let Ok(mut g) = ALICE_SESSION_TOKEN.lock()
    {
        *g = Some(t.to_owned());
    }
}

fn cached_token() -> Option<String> {
    ALICE_SESSION_TOKEN.lock().ok().and_then(|g| g.clone())
}

fn valid_thread_id(id: &str) -> bool {
    (6..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn parse_action_cards(val: &serde_json::Value) -> Vec<AliceActionCard> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let card_type = item["type"].as_str()?.to_owned();
            let card_id = item["cardId"]
                .as_str()
                .unwrap_or("card")
                .to_owned();
            let models = item["models"]
                .as_array()
                .map(|m| {
                    m.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            Some(AliceActionCard {
                card_type,
                card_id,
                label: item["label"].as_str().unwrap_or("").to_owned(),
                summary: item["summary"]
                    .as_str()
                    .or_else(|| item["reason"].as_str())
                    .unwrap_or("")
                    .to_owned(),
                checkout_url: item["checkoutUrl"].as_str().map(str::to_owned),
                amount_usd: item["amountUsd"].as_f64(),
                approx_rub: item["approxRub"].as_f64(),
                key_name: item["name"].as_str().map(str::to_owned),
                unlimited_quota: item["unlimitedQuota"].as_bool().unwrap_or(true),
                limit_usd: item["limitUsd"].as_f64(),
                ttl_days: item["ttlDays"].as_i64(),
                models,
                done_note: None,
            })
        })
        .collect()
}

/// Strictly redacted diagnostic summary for troubleshooting with Alice.
/// Never includes API keys, auth tokens, passwords, or full filesystem paths.
pub fn build_redacted_diagnostics(
    lang: Lang,
    app_version: &str,
    active_origin: &str,
    route_mode: &str,
    model_count: usize,
    config_synced: bool,
) -> String {
    let header = match lang {
        Lang::Ru => "[Диагностика ModelSeed OpenCode — секреты скрыты]",
        Lang::Zh => "[ModelSeed OpenCode 脱敏诊断 — 不含任何密钥]",
        Lang::En => "[ModelSeed OpenCode Diagnostics — secrets redacted]",
    };
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    format!(
        "{header}\n\
         - App: ModelSeed OpenCode v{app_version} ({os}-{arch})\n\
         - API route: {active_origin} (mode={route_mode})\n\
         - opencode.json synced: {config_synced}, models={model_count}"
    )
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::*;
    use crate::api::{ApiError, account_request, now_unix_secs, send_json};

    pub fn load_threads(
        account: &mut StoredAccount,
    ) -> Result<(bool, String, Vec<AliceThreadSummary>), ApiError> {
        let (st_body, _) = account_request("GET", "/api/support-assistant/status", account, None, &[])?;
        cache_token(st_body["sessionToken"].as_str());
        let enabled = st_body["enabled"].as_bool().unwrap_or(true);
        let support_email = st_body["supportEmail"]
            .as_str()
            .unwrap_or("admin@modelseed.dev")
            .to_owned();

        let (th_body, _) = account_request("GET", "/api/support-assistant/threads", account, None, &[])?;
        let mut threads = Vec::new();
        if let Some(arr) = th_body["threads"].as_array() {
            for t in arr {
                if let Some(id) = t["id"].as_str() {
                    threads.push(AliceThreadSummary {
                        id: id.to_owned(),
                        title: t["title"].as_str().unwrap_or("Chat").to_owned(),
                        updated_at: t["updatedAt"].as_i64().unwrap_or(0),
                    });
                }
            }
        }
        Ok((enabled, support_email, threads))
    }

    pub fn open_thread(
        account: &mut StoredAccount,
        thread_id: &str,
    ) -> Result<Vec<AliceMessage>, ApiError> {
        if !valid_thread_id(thread_id) {
            return Err(ApiError::new(400, "invalid_request"));
        }
        let (body, _) = account_request(
            "GET",
            &format!("/api/support-assistant/threads/{thread_id}"),
            account,
            None,
            &[],
        )?;
        let mut msgs = Vec::new();
        if let Some(arr) = body["thread"]["messages"].as_array() {
            for (idx, m) in arr.iter().enumerate() {
                msgs.push(AliceMessage {
                    id: m["id"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("m-{idx}")),
                    role: m["role"].as_str().unwrap_or("assistant").to_owned(),
                    content: m["content"].as_str().unwrap_or("").to_owned(),
                    action_cards: parse_action_cards(&m["actionCards"]),
                });
            }
        }
        Ok(msgs)
    }

    pub fn send_message(
        account: &mut StoredAccount,
        message: &str,
        thread_id: Option<&str>,
        lang: Lang,
        diag_attachment: Option<&str>,
    ) -> Result<(String, String, Vec<AliceActionCard>), ApiError> {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return Err(ApiError::new(400, "invalid_message"));
        }
        let mut support_token = match cached_token() {
            Some(t) => t,
            None => {
                let (st, _) =
                    account_request("GET", "/api/support-assistant/status", account, None, &[])?;
                let tok = st["sessionToken"]
                    .as_str()
                    .ok_or_else(|| ApiError::new(503, "alice_unavailable"))?
                    .to_owned();
                cache_token(Some(&tok));
                tok
            }
        };

        let mut payload = json!({
            "message": trimmed.chars().take(1180).collect::<String>(),
            "threadId": thread_id.unwrap_or(""),
            "lang": if lang == Lang::En { "en" } else { "ru" },
            "pagePath": "/opencode",
            "stream": false,
        });
        if let Some(diag) = diag_attachment.filter(|d| !d.trim().is_empty()) {
            payload["clientDiagnostics"] = Value::String(diag.chars().take(3800).collect());
        }

        let referer = format!("{CONSOLE_ORIGIN}/desktop");
        for attempt in 0..2 {
            let res = account_request(
                "POST",
                "/api/support-assistant/chat",
                account,
                Some(&payload),
                &[
                    ("Referer", referer.as_str()),
                    ("X-Support-Session", support_token.as_str()),
                ],
            );
            match res {
                Ok((body, _)) => {
                    cache_token(body["sessionToken"].as_str());
                    let tid = body["threadId"].as_str().unwrap_or("").to_owned();
                    let reply = body["reply"].as_str().unwrap_or("").to_owned();
                    let cards = parse_action_cards(&body["actionCards"]);
                    return Ok((tid, reply, cards));
                }
                Err(err) if err.status == 403 && err.code == "session_token_required" && attempt == 0 => {
                    let (st, _) =
                        account_request("GET", "/api/support-assistant/status", account, None, &[])?;
                    support_token = st["sessionToken"]
                        .as_str()
                        .ok_or_else(|| ApiError::new(503, "alice_unavailable"))?
                        .to_owned();
                    cache_token(Some(&support_token));
                }
                Err(err) => return Err(err),
            }
        }
        Err(ApiError::new(503, "alice_unavailable"))
    }

    pub fn create_api_key(
        account: &mut StoredAccount,
        name: &str,
        unlimited_quota: bool,
        limit_usd: Option<f64>,
        ttl_days: Option<i64>,
        models: &[String],
    ) -> Result<String, ApiError> {
        let clean_name: String = name.trim().chars().take(50).collect();
        let final_name = if clean_name.is_empty() {
            "ModelSeed OpenCode".to_owned()
        } else {
            clean_name
        };
        let remain_quota: i64 = if unlimited_quota {
            0
        } else {
            let cap = limit_usd.unwrap_or(5.0).clamp(0.5, 1000.0);
            (cap * 500_000.0).round() as i64
        };
        let expired_time: i64 = match ttl_days.filter(|d| *d > 0) {
            Some(days) => now_unix_secs() + days.min(365) * 86_400,
            None => -1,
        };
        let payload = json!({
            "name": final_name,
            "remain_quota": remain_quota,
            "expired_time": expired_time,
            "unlimited_quota": unlimited_quota,
            "model_limits_enabled": !models.is_empty(),
            "model_limits": models.join(","),
        });
        let (body, _) = account_request("POST", "/api/token/", account, Some(&payload), &[])?;
        let raw_key = body["data"]["key"]
            .as_str()
            .or_else(|| body["data"].as_str())
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        let full = if raw_key.starts_with("sk-") {
            raw_key.to_owned()
        } else {
            format!("sk-{raw_key}")
        };
        Ok(full)
    }

    pub fn run_network_diagnostic(
        lang: Lang,
        app_version: &str,
        active_origin: &str,
        route_mode: &str,
        model_count: usize,
        config_synced: bool,
    ) -> String {
        let mut lines = vec![build_redacted_diagnostics(
            lang,
            app_version,
            active_origin,
            route_mode,
            model_count,
            config_synced,
        )];
        for (label, url) in [
            ("console", format!("{CONSOLE_ORIGIN}/api/status")),
            ("global-api", format!("{GLOBAL_API_ORIGIN}/api/status")),
            ("ru-api", format!("{RU_API_ORIGIN}/api/status")),
        ] {
            let t0 = Instant::now();
            let res = send_json("GET", &url, &[], None, Duration::from_secs(5));
            let ms = t0.elapsed().as_millis();
            match res {
                Ok(r) => lines.push(format!("- Probe {label}: HTTP {} ({ms} ms)", r.status)),
                Err(e) => lines.push(format!("- Probe {label}: FAILED ({}, {ms} ms)", e.code)),
            }
        }
        lines.join("\n")
    }
}

#[cfg(target_arch = "wasm32")]
mod native {
    use super::*;
    use crate::api::ApiError;

    pub fn load_threads(
        _a: &mut StoredAccount,
    ) -> Result<(bool, String, Vec<AliceThreadSummary>), ApiError> {
        Ok((false, "admin@modelseed.dev".to_owned(), Vec::new()))
    }
    pub fn open_thread(_a: &mut StoredAccount, _id: &str) -> Result<Vec<AliceMessage>, ApiError> {
        Ok(Vec::new())
    }
    pub fn send_message(
        _a: &mut StoredAccount,
        _m: &str,
        _t: Option<&str>,
        _l: Lang,
        _d: Option<&str>,
    ) -> Result<(String, String, Vec<AliceActionCard>), ApiError> {
        Err(ApiError::new(501, "alice_unavailable"))
    }
    pub fn create_api_key(
        _a: &mut StoredAccount,
        _n: &str,
        _u: bool,
        _l: Option<f64>,
        _t: Option<i64>,
        _m: &[String],
    ) -> Result<String, ApiError> {
        Err(ApiError::new(501, "service_unavailable"))
    }
    pub fn run_network_diagnostic(
        lang: Lang,
        app_version: &str,
        active_origin: &str,
        route_mode: &str,
        model_count: usize,
        config_synced: bool,
    ) -> String {
        build_redacted_diagnostics(lang, app_version, active_origin, route_mode, model_count, config_synced)
    }
}

pub use native::{
    create_api_key, load_threads, open_thread, run_network_diagnostic, send_message,
};
