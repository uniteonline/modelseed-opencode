//! ModelSeed HTTPS transport, session auto-renewal, route resolution,
//! balance/usage stats fetching, and live model catalog discovery.

use std::sync::atomic::Ordering;

use crate::types::{
    ApiRouteMode, CONSOLE_ORIGIN, GLOBAL_API_ORIGIN, ModelCostPerMillion, ModelEntry,
    ModelUsageRow, ModelseedSession, ModelseedStats, RU_API_ORIGIN, StoredAccount,
    SubscriptionSummary, UserSummary, WEB_ORIGIN,
};

pub use crate::oauth::{
    authorize_from_bundle, password_login, revoke_device, run_browser_oauth, verify_2fa,
};

#[derive(Clone, Debug)]
pub struct ApiError {
    pub status: u16,
    pub code: String,
}

impl ApiError {
    pub fn new(status: u16, code: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
        }
    }
}

pub fn now_unix_secs() -> i64 {
    opencode_platform::wall_ms() / 1_000
}

pub fn now_unix_ms() -> i64 {
    opencode_platform::wall_ms()
}

fn random_base64url_43() -> String {
    use base64::Engine as _;
    use std::collections::hash_map::RandomState;
    use std::hash::BuildHasher as _;
    use std::sync::atomic::AtomicU64;

    static SEQ: AtomicU64 = AtomicU64::new(1);
    let mut hasher = rune_sha::Sha256::new();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    hasher.update(seq.to_le_bytes());
    hasher.update(now_unix_ms().to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    for i in 0_u64..8 {
        let state = RandomState::new();
        hasher.update(state.hash_one((i, seq)).to_le_bytes());
    }
    let bytes = hasher.finalize();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn create_pkce_pair() -> (String, String) {
    let verifier = random_base64url_43();
    let hex_bytes = rune_sha::hex_lower_32(&rune_sha::sha256(verifier.as_bytes()));
    let challenge = String::from_utf8_lossy(&hex_bytes).into_owned();
    (verifier, challenge)
}

pub fn create_oauth_state() -> String {
    random_base64url_43()
}

pub fn desktop_platform() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        if cfg!(target_arch = "aarch64") {
            "macos-aarch64"
        } else {
            "macos-x86_64"
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        "windows-x64"
    }
}

pub fn is_valid_token_text(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'-'))
}

pub fn is_valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::*;
    use crate::config_sync::classify_model_family;

    const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
    const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
    const PROBE_TIMEOUT: Duration = Duration::from_secs(4);

    pub(crate) fn https_agent() -> &'static ureq::Agent {
        static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
        AGENT.get_or_init(|| {
            let cfg = net_trust::with_external_buffers(net_trust::agent_config())
                .http_status_as_error(false)
                .https_only(true)
                .max_redirects(0)
                .timeout_connect(Some(CONNECT_TIMEOUT))
                .timeout_global(Some(REQUEST_TIMEOUT))
                .build();
            net_trust::build_agent(cfg)
        })
    }

    pub(crate) struct RawResponse {
        pub status: u16,
        pub body: Value,
        pub renewed_token: Option<String>,
        pub renewed_expires: Option<i64>,
        pub renewed_session: Option<String>,
    }

    pub(crate) fn send_json(
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        payload: Option<&Value>,
        timeout: Duration,
    ) -> Result<RawResponse, ApiError> {
        let agent = https_agent();
        let resp = if method == "POST" {
            let body_str = payload
                .map(|v| serde_json::to_string(v).unwrap_or_else(|_| "{}".to_owned()))
                .unwrap_or_else(|| "{}".to_owned());
            let mut req = agent
                .post(url)
                .config()
                .timeout_global(Some(timeout))
                .build()
                .header("Accept", "application/json")
                .header("Cache-Control", "no-store")
                .header("Content-Type", "application/json");
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            req.send(body_str.as_str())
        } else {
            let mut req = agent
                .get(url)
                .config()
                .timeout_global(Some(timeout))
                .build()
                .header("Accept", "application/json")
                .header("Cache-Control", "no-store");
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            req.call()
        }
        .map_err(|_| ApiError::new(0, "network_unavailable"))?;

        let status = resp.status().as_u16();
        let renewed_token = resp
            .headers()
            .get("x-auth-token")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let renewed_expires = resp
            .headers()
            .get("x-auth-expires-at")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<i64>().ok());
        let renewed_session = resp
            .headers()
            .get("x-auth-session")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);

        let text = resp
            .into_body()
            .read_to_string()
            .map_err(|_| ApiError::new(502, "invalid_response"))?;
        let body: Value = serde_json::from_str(&text)
            .map_err(|_| ApiError::new(status, "invalid_response"))?;

        Ok(RawResponse {
            status,
            body,
            renewed_token,
            renewed_expires,
            renewed_session,
        })
    }

    pub(crate) fn parse_session(raw: &Value) -> Result<ModelseedSession, ApiError> {
        let sess = raw
            .get("session")
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        let access_token = raw
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|s| is_valid_token_text(s))
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?
            .to_owned();
        let refresh_token = raw
            .get("refresh_token")
            .and_then(Value::as_str)
            .filter(|s| is_valid_token_text(s))
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?
            .to_owned();
        let access_expires_at = raw
            .get("access_expires_at")
            .and_then(Value::as_i64)
            .filter(|v| *v > 0)
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        let session_id = sess
            .get("sid")
            .and_then(Value::as_str)
            .filter(|s| is_valid_id(s))
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?
            .to_owned();
        let session_expires_at = sess
            .get("expires_at")
            .and_then(Value::as_i64)
            .filter(|v| *v > 0)
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        let user_id = raw
            .get("user_id")
            .and_then(Value::as_i64)
            .filter(|v| *v > 0)
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        Ok(ModelseedSession {
            access_token,
            refresh_token,
            access_expires_at,
            session_id,
            session_expires_at,
            user_id,
        })
    }

    fn apply_renewal(account: &mut StoredAccount, resp: &RawResponse) -> bool {
        if resp.renewed_session.as_deref() == Some(account.session.session_id.as_str())
            && let Some(token) = resp.renewed_token.as_deref().filter(|t| is_valid_token_text(t))
            && let Some(exp) = resp.renewed_expires
            && exp > account.session.access_expires_at
            && exp <= account.session.session_expires_at
        {
            account.session.access_token = token.to_owned();
            account.session.access_expires_at = exp;
            return true;
        }
        false
    }

    fn refresh_session(account: &mut StoredAccount) -> Result<(), ApiError> {
        let url = format!("{CONSOLE_ORIGIN}/api/user/auth/installer/refresh");
        let resp = send_json(
            "POST",
            &url,
            &[
                ("Origin", CONSOLE_ORIGIN),
                ("X-Auth-Session", &account.session.session_id),
                ("X-Auth-Refresh-Token", &account.session.refresh_token),
            ],
            Some(&json!({})),
            REQUEST_TIMEOUT,
        )?;
        if resp.status < 200 || resp.status >= 300 || resp.body["success"] == false {
            let code = resp.body["code"].as_str().unwrap_or("session_expired");
            return Err(ApiError::new(resp.status, code));
        }
        let next = parse_session(&resp.body["data"])?;
        if next.session_id != account.session.session_id || next.user_id != account.session.user_id
        {
            return Err(ApiError::new(502, "invalid_response"));
        }
        account.session = next;
        Ok(())
    }

    pub(crate) fn account_request(
        method: &str,
        path: &str,
        account: &mut StoredAccount,
        payload: Option<&Value>,
        extra_headers: &[(&str, &str)],
    ) -> Result<(Value, bool), ApiError> {
        let url = format!("{CONSOLE_ORIGIN}{path}");
        let mut renewed_any = false;
        for attempt in 0..2 {
            let auth_hdr = format!("Bearer {}", account.session.access_token);
            let user_id_str = account.session.user_id.to_string();
            let mut hdrs = vec![
                ("Origin", CONSOLE_ORIGIN),
                ("X-Modelseed-Surface", "user"),
                ("Authorization", auth_hdr.as_str()),
                ("New-Api-User", user_id_str.as_str()),
                ("X-Auth-Session", account.session.session_id.as_str()),
                ("X-Auth-Renew", "1"),
            ];
            hdrs.extend_from_slice(extra_headers);
            let resp = send_json(method, &url, &hdrs, payload, REQUEST_TIMEOUT)?;
            if apply_renewal(account, &resp) {
                renewed_any = true;
            }
            if resp.status == 401 && attempt == 0 {
                refresh_session(account)?;
                renewed_any = true;
                continue;
            }
            if resp.status < 200 || resp.status >= 300 || resp.body["success"] == false {
                let code = resp.body["code"].as_str().unwrap_or(if resp.status == 401 {
                    "session_expired"
                } else {
                    "service_unavailable"
                });
                return Err(ApiError::new(resp.status, code));
            }
            return Ok((resp.body, renewed_any));
        }
        Err(ApiError::new(401, "session_expired"))
    }

    pub fn resolve_api_origin(mode: ApiRouteMode) -> String {
        match mode {
            ApiRouteMode::Global => return GLOBAL_API_ORIGIN.to_owned(),
            ApiRouteMode::Ru => return RU_API_ORIGIN.to_owned(),
            ApiRouteMode::Auto => {}
        }
        let ru_t0 = Instant::now();
        let ru_ok = send_json(
            "GET",
            &format!("{RU_API_ORIGIN}/api/status"),
            &[],
            None,
            PROBE_TIMEOUT,
        )
        .is_ok_and(|r| r.status >= 200 && r.status < 500);
        let ru_ms = ru_t0.elapsed().as_millis();

        let gl_t0 = Instant::now();
        let gl_ok = send_json(
            "GET",
            &format!("{GLOBAL_API_ORIGIN}/api/status"),
            &[],
            None,
            PROBE_TIMEOUT,
        )
        .is_ok_and(|r| r.status >= 200 && r.status < 500);
        let gl_ms = gl_t0.elapsed().as_millis();

        match (ru_ok, gl_ok) {
            (true, false) => RU_API_ORIGIN.to_owned(),
            (false, true) => GLOBAL_API_ORIGIN.to_owned(),
            (true, true) if ru_ms + 40 < gl_ms => RU_API_ORIGIN.to_owned(),
            _ => GLOBAL_API_ORIGIN.to_owned(),
        }
    }

    pub fn fetch_ruble_rate() -> Option<f64> {
        let resp = send_json(
            "GET",
            &format!("{WEB_ORIGIN}/fx.json"),
            &[],
            None,
            PROBE_TIMEOUT,
        )
        .ok()?;
        resp.body["rates"]["RUB"].as_f64().filter(|r| *r > 0.0)
    }

    fn parse_price_per_million(raw: &Value) -> Option<f64> {
        let per_tok = raw
            .as_f64()
            .or_else(|| raw.as_str().and_then(|s| s.trim().parse::<f64>().ok()))?;
        if !per_tok.is_finite() || per_tok < 0.0 {
            return None;
        }
        let per_m = per_tok * 1_000_000.0;
        Some((per_m * 1_000_000.0).round() / 1_000_000.0)
    }

    fn parse_model_entry(item: &Value, id: &str) -> ModelEntry {
        let name = item["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
            .to_owned();
        let context_length = item["context_length"]
            .as_u64()
            .or_else(|| item["top_provider"]["context_length"].as_u64())
            .filter(|&v| v > 0);
        let max_output_tokens = item["max_completion_tokens"]
            .as_u64()
            .or_else(|| item["max_output_tokens"].as_u64())
            .or_else(|| item["top_provider"]["max_completion_tokens"].as_u64())
            .filter(|&v| v > 0);

        let arch = &item["architecture"];
        let input_modalities: Vec<String> = arch["input_modalities"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let output_modalities: Vec<String> = arch["output_modalities"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let params: Vec<&str> = item["supported_parameters"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let supports_tools = if params.is_empty() {
            true
        } else {
            params.iter().any(|p| *p == "tools" || *p == "tool_choice")
        };

        let reasoning_obj = &item["reasoning"];
        let reasoning_efforts: Vec<String> = reasoning_obj["supported_efforts"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let supports_reasoning = !reasoning_efforts.is_empty()
            || reasoning_obj["mandatory"].as_bool() == Some(true)
            || reasoning_obj["default_enabled"].as_bool() == Some(true)
            || params
                .iter()
                .any(|p| *p == "reasoning" || *p == "reasoning_effort" || *p == "include_reasoning");

        let pricing = &item["pricing"];
        let cost = match (
            parse_price_per_million(&pricing["prompt"]),
            parse_price_per_million(&pricing["completion"]),
        ) {
            (Some(input), Some(output)) => Some(ModelCostPerMillion {
                input,
                output,
                cache_read: parse_price_per_million(&pricing["input_cache_read"]),
                cache_write: parse_price_per_million(&pricing["input_cache_write"]),
            }),
            _ => None,
        };

        ModelEntry {
            id: id.to_owned(),
            name,
            family: classify_model_family(id).to_owned(),
            context_length,
            max_output_tokens,
            input_modalities,
            output_modalities,
            supports_tools,
            supports_reasoning,
            reasoning_efforts,
            cost,
        }
    }

    pub fn fetch_models(api_origin: &str, api_key: &str) -> Result<Vec<ModelEntry>, ApiError> {
        let auth = format!("Bearer {api_key}");
        let resp = send_json(
            "GET",
            &format!("{}/v1/models", api_origin.trim_end_matches('/')),
            &[("Authorization", auth.as_str())],
            None,
            REQUEST_TIMEOUT,
        )?;
        if resp.status < 200 || resp.status >= 300 {
            return Err(ApiError::new(resp.status, "service_unavailable"));
        }
        let arr = resp.body["data"]
            .as_array()
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        let mut seen = std::collections::HashSet::new();
        let mut list = Vec::new();
        for item in arr {
            if let Some(id) = item["id"].as_str().map(str::trim).filter(|s| !s.is_empty())
                && seen.insert(id.to_owned())
            {
                list.push(parse_model_entry(item, id));
            }
        }
        list.sort_by(|a, b| a.family.cmp(&b.family).then_with(|| a.id.cmp(&b.id)));
        Ok(list)
    }

    pub fn fetch_overview_and_stats(
        account: &mut StoredAccount,
    ) -> Result<(UserSummary, ModelseedStats, bool), ApiError> {
        let mut renewed = false;
        let (user_body, r1) = account_request("GET", "/api/user/self", account, None, &[])?;
        renewed |= r1;
        let user_raw = &user_body["data"];

        let now_sec = now_unix_secs();
        let today_start = now_sec - (now_sec.rem_euclid(86_400));
        let seven_days_ago = now_sec.saturating_sub(7 * 86_400);

        let today_raw = account_request(
            "GET",
            &format!(
                "/api/data/self?start_timestamp={today_start}&end_timestamp={now_sec}&default_time=hour"
            ),
            account,
            None,
            &[],
        )
        .map(|(v, r)| {
            renewed |= r;
            v["data"].clone()
        })
        .unwrap_or(Value::Array(Vec::new()));

        let week_raw = account_request(
            "GET",
            &format!(
                "/api/data/self?start_timestamp={seven_days_ago}&end_timestamp={now_sec}&default_time=day"
            ),
            account,
            None,
            &[],
        )
        .map(|(v, r)| {
            renewed |= r;
            v["data"].clone()
        })
        .unwrap_or(Value::Array(Vec::new()));

        let sessions_raw = account_request(
            "GET",
            &format!(
                "/api/log/self/sessions?start_timestamp={seven_days_ago}&end_timestamp={now_sec}&page=1"
            ),
            account,
            None,
            &[],
        )
        .map(|(v, r)| {
            renewed |= r;
            v["data"].clone()
        })
        .unwrap_or(Value::Null);

        let subs_raw = account_request("GET", "/api/subscription/self", account, None, &[])
            .map(|(v, r)| {
                renewed |= r;
                v["data"].clone()
            })
            .unwrap_or(Value::Null);

        let total_quota = user_raw["quota"].as_f64().unwrap_or(0.0).max(0.0);
        let used_quota = user_raw["used_quota"].as_f64().unwrap_or(0.0).max(0.0);

        let mut sub_quota = 0.0_f64;
        let mut subscriptions = Vec::new();
        let sub_items = subs_raw
            .as_array()
            .or_else(|| subs_raw.get("subscriptions").and_then(Value::as_array));
        if let Some(items) = sub_items {
            for item in items {
                let s = item.get("subscription").unwrap_or(item);
                let status = s["status"].as_str().unwrap_or("");
                let end_time = s["end_time"].as_i64().unwrap_or(0);
                if status == "active" && (end_time == 0 || end_time > now_sec) {
                    let tot = s["amount_total"].as_f64().unwrap_or(0.0).max(0.0);
                    let used = s["amount_used"].as_f64().unwrap_or(0.0).max(0.0);
                    let rem = (tot - used).max(0.0);
                    sub_quota += rem;
                    subscriptions.push(SubscriptionSummary {
                        id: s["id"].as_i64().unwrap_or(0),
                        plan_title: s["plan_title"]
                            .as_str()
                            .filter(|t| !t.is_empty())
                            .unwrap_or("Plan")
                            .to_owned(),
                        remaining_credits: rem / 500.0,
                        total_credits: tot / 500.0,
                    });
                }
            }
        }

        let mut today_quota = 0.0_f64;
        let mut today_requests = 0_u64;
        if let Some(rows) = today_raw.as_array() {
            for row in rows {
                today_quota += row["quota"].as_f64().unwrap_or(0.0).max(0.0);
                today_requests += row["count"].as_u64().unwrap_or(0);
            }
        }

        let mut by_model: std::collections::BTreeMap<String, (u64, u64, f64)> =
            std::collections::BTreeMap::new();
        let mut calls_7d = 0_u64;
        let mut tokens_7d = 0_u64;
        let mut quota_7d = 0.0_f64;
        if let Some(rows) = week_raw.as_array() {
            for row in rows {
                let model = row["model_name"].as_str().unwrap_or("unknown").to_owned();
                let count = row["count"].as_u64().unwrap_or(0);
                let toks = row["token_used"].as_u64().unwrap_or(0);
                let q = row["quota"].as_f64().unwrap_or(0.0).max(0.0);
                calls_7d += count;
                tokens_7d += toks;
                quota_7d += q;
                let entry = by_model.entry(model).or_insert((0, 0, 0.0));
                entry.0 += count;
                entry.1 += toks;
                entry.2 += q;
            }
        }
        let mut models_7d: Vec<ModelUsageRow> = by_model
            .into_iter()
            .map(|(model_name, (calls, tokens, q))| ModelUsageRow {
                model_name,
                calls,
                tokens,
                credits: q / 500.0,
            })
            .collect();
        models_7d.sort_by(|a, b| {
            b.credits
                .partial_cmp(&a.credits)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.calls.cmp(&a.calls))
        });

        let mut cache_read_7d = 0_u64;
        let mut prompt_7d = 0_u64;
        let session_items = sessions_raw
            .as_array()
            .or_else(|| sessions_raw.get("items").and_then(Value::as_array));
        if let Some(items) = session_items {
            for s in items {
                cache_read_7d += s["cache_read_tokens"].as_u64().unwrap_or(0);
                prompt_7d += s["prompt_tokens"].as_u64().unwrap_or(0);
            }
        }
        let cache_hit_pct = if prompt_7d > 0 {
            Some(((cache_read_7d as f64 / prompt_7d as f64) * 100.0).clamp(0.0, 100.0))
        } else {
            None
        };

        let display_name = user_raw["display_name"]
            .as_str()
            .or_else(|| user_raw["username"].as_str())
            .or_else(|| user_raw["email"].as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("ModelSeed")
            .trim()
            .to_owned();
        let user = UserSummary {
            id: user_raw["id"].as_i64().unwrap_or(account.session.user_id),
            name: display_name,
            email: user_raw["email"].as_str().unwrap_or("").trim().to_owned(),
        };
        let stats = ModelseedStats {
            total_credits: total_quota / 500.0,
            plan_credits: sub_quota / 500.0,
            topup_credits: (total_quota - sub_quota).max(0.0) / 500.0,
            today_used_credits: today_quota / 500.0,
            today_requests,
            total_used_credits: used_quota / 500.0,
            rub_per_usd: fetch_ruble_rate(),
            calls_7d,
            tokens_7d,
            credits_7d: quota_7d / 500.0,
            cache_read_tokens_7d: cache_read_7d,
            cache_hit_pct,
            models_7d,
            subscriptions,
            updated_at_ms: now_unix_ms(),
        };
        Ok((user, stats, renewed))
    }
}

#[cfg(target_arch = "wasm32")]
mod native {
    use super::*;

    pub fn resolve_api_origin(mode: ApiRouteMode) -> String {
        match mode {
            ApiRouteMode::Ru => RU_API_ORIGIN.to_owned(),
            _ => GLOBAL_API_ORIGIN.to_owned(),
        }
    }
    pub fn fetch_models(_origin: &str, _key: &str) -> Result<Vec<ModelEntry>, ApiError> {
        Ok(Vec::new())
    }
    pub fn fetch_overview_and_stats(
        _a: &mut StoredAccount,
    ) -> Result<(UserSummary, ModelseedStats, bool), ApiError> {
        Err(ApiError::new(501, "service_unavailable"))
    }
}

pub use native::{fetch_models, fetch_overview_and_stats, resolve_api_origin};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::{account_request, parse_session, send_json};
