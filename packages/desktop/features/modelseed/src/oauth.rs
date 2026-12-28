//! ModelSeed authentication flows: PKCE browser OAuth loopback server,
//! email/password login, 2FA verification, token exchange, and device revocation.

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use crate::api::{
        ApiError, account_request, create_oauth_state, create_pkce_pair, desktop_platform,
        is_valid_id, is_valid_token_text, parse_session, send_json,
    };
    use crate::i18n::Lang;
    use crate::types::{CONSOLE_ORIGIN, OAuthProvider, StoredAccount};

    const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
    const PROBE_TIMEOUT: Duration = Duration::from_secs(4);
    const OAUTH_TIMEOUT: Duration = Duration::from_secs(300);

    pub fn password_login(username: &str, password: &str) -> Result<Value, ApiError> {
        let status_resp = send_json(
            "GET",
            &format!("{CONSOLE_ORIGIN}/api/status"),
            &[],
            None,
            REQUEST_TIMEOUT,
        )?;
        let flags = &status_resp.body["data"];
        if flags["turnstile_check"].as_bool() == Some(true)
            || flags["password_login_encryption_enabled"].as_bool() == Some(true)
        {
            return Err(ApiError::new(400, "browser_verification"));
        }
        if flags["password_login_enabled"].as_bool() == Some(false) {
            return Err(ApiError::new(400, "password_disabled"));
        }
        let resp = send_json(
            "POST",
            &format!("{CONSOLE_ORIGIN}/api/user/login"),
            &[("Origin", CONSOLE_ORIGIN)],
            Some(&json!({ "username": username, "password": password })),
            REQUEST_TIMEOUT,
        )?;
        if resp.status < 200 || resp.status >= 300 || resp.body["success"] == false {
            let code = resp.body["code"].as_str().unwrap_or("invalid_credentials");
            return Err(ApiError::new(resp.status, code));
        }
        Ok(resp.body["data"].clone())
    }

    pub fn verify_2fa(flow_token: &str, code: &str) -> Result<Value, ApiError> {
        let resp = send_json(
            "POST",
            &format!("{CONSOLE_ORIGIN}/api/user/login/verify"),
            &[("Origin", CONSOLE_ORIGIN)],
            Some(&json!({ "flow_token": flow_token, "method": "2fa", "code": code })),
            REQUEST_TIMEOUT,
        )?;
        if resp.status < 200 || resp.status >= 300 || resp.body["success"] == false {
            let code = resp.body["code"].as_str().unwrap_or("invalid_credentials");
            return Err(ApiError::new(resp.status, code));
        }
        Ok(resp.body["data"].clone())
    }

    pub fn authorize_from_bundle(bundle: &Value) -> Result<StoredAccount, ApiError> {
        let user = bundle
            .get("user")
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        if user.get("role").and_then(Value::as_i64).unwrap_or(0) >= 10 {
            return Err(ApiError::new(403, "user_account_required"));
        }
        let access = bundle
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|s| is_valid_token_text(s))
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        let sid = bundle
            .pointer("/session/sid")
            .and_then(Value::as_str)
            .filter(|s| is_valid_id(s))
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        let uid = user
            .get("id")
            .and_then(Value::as_i64)
            .filter(|v| *v > 0)
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?
            .to_string();

        let (verifier, challenge) = create_pkce_pair();
        let auth_hdr = format!("Bearer {access}");
        let hdrs = [
            ("Origin", CONSOLE_ORIGIN),
            ("Authorization", auth_hdr.as_str()),
            ("X-Auth-Session", sid),
            ("New-Api-User", uid.as_str()),
        ];
        let auth_resp = send_json(
            "POST",
            &format!("{CONSOLE_ORIGIN}/api/installer/desktop/authorize"),
            &hdrs,
            Some(&json!({
                "challenge": challenge,
                "platform": desktop_platform(),
                "app": "opencode",
            })),
            REQUEST_TIMEOUT,
        );
        send_json(
            "POST",
            &format!("{CONSOLE_ORIGIN}/api/user/auth/logout"),
            &hdrs,
            Some(&json!({})),
            PROBE_TIMEOUT,
        )
        .ok();
        let resp = auth_resp?;
        if resp.status < 200 || resp.status >= 300 || resp.body["success"] == false {
            let code = resp.body["code"].as_str().unwrap_or("service_unavailable");
            return Err(ApiError::new(resp.status, code));
        }
        let code = resp.body["data"]["code"]
            .as_str()
            .filter(|s| is_valid_id(s))
            .ok_or_else(|| ApiError::new(502, "invalid_response"))?;
        exchange_desktop(code, &verifier)
    }

    pub fn exchange_desktop(code: &str, verifier: &str) -> Result<StoredAccount, ApiError> {
        let resp = send_json(
            "POST",
            &format!("{CONSOLE_ORIGIN}/api/installer/desktop/exchange"),
            &[("Origin", CONSOLE_ORIGIN), ("X-Modelseed-Surface", "user")],
            Some(&json!({ "code": code, "verifier": verifier })),
            REQUEST_TIMEOUT,
        )?;
        if resp.status < 200 || resp.status >= 300 || resp.body["success"] == false {
            let err_code = resp.body["code"].as_str().unwrap_or("service_unavailable");
            return Err(ApiError::new(resp.status, err_code));
        }
        let data = &resp.body["data"];
        let mut acc = StoredAccount {
            device_id: data["device_id"]
                .as_str()
                .filter(|s| is_valid_id(s))
                .ok_or_else(|| ApiError::new(502, "invalid_response"))?
                .to_owned(),
            api_key: data["api_key"]
                .as_str()
                .filter(|s| is_valid_token_text(s))
                .ok_or_else(|| ApiError::new(502, "invalid_response"))?
                .to_owned(),
            key_expires_at: data["key_expires_at"]
                .as_i64()
                .filter(|v| *v > 0)
                .ok_or_else(|| ApiError::new(502, "invalid_response"))?,
            session: parse_session(&data["session"])?,
            pending_ack: data["device_code"]
                .as_str()
                .filter(|s| is_valid_id(s))
                .map(str::to_owned),
            selected_model: None,
        };
        if let Some(ack_code) = acc.pending_ack.clone()
            && send_json(
                "POST",
                &format!("{CONSOLE_ORIGIN}/api/installer/device/ack"),
                &[("Origin", CONSOLE_ORIGIN), ("X-Modelseed-Surface", "user")],
                Some(&json!({ "device_code": ack_code })),
                REQUEST_TIMEOUT,
            )
            .is_ok_and(|r| r.status >= 200 && r.status < 300 && r.body["success"] != false)
        {
            acc.pending_ack = None;
        }
        Ok(acc)
    }

    pub fn revoke_device(account: &mut StoredAccount) {
        account_request(
            "POST",
            "/api/installer/device/revoke",
            account,
            Some(&json!({ "id": account.device_id })),
            &[],
        )
        .ok();
    }

    fn callback_html(ok: bool, lang: Lang) -> String {
        let (title, body) = match (lang, ok) {
            (Lang::Zh, true) => (
                "登录成功 · ModelSeed OpenCode",
                "您的 ModelSeed 账号已连接到 OpenCode，API Key、Base URL 与全量模型已自动配置。现在可以关闭此页面并返回 OpenCode。",
            ),
            (Lang::Zh, false) => (
                "登录未完成 · ModelSeed OpenCode",
                "登录未能完成，请返回 ModelSeed OpenCode 重试。",
            ),
            (Lang::Ru, true) => (
                "Вход выполнен · ModelSeed OpenCode",
                "Аккаунт ModelSeed подключён к OpenCode: ключ, Base URL и все модели настроены автоматически. Эту вкладку можно закрыть.",
            ),
            (Lang::Ru, false) => (
                "Вход не завершён · ModelSeed OpenCode",
                "Не удалось завершить вход. Вернитесь в ModelSeed OpenCode и повторите попытку.",
            ),
            (Lang::En, true) => (
                "Signed in · ModelSeed OpenCode",
                "Your ModelSeed account is connected to OpenCode with API key, Base URL, and models ready. You can close this tab.",
            ),
            (Lang::En, false) => (
                "Sign-in incomplete · ModelSeed OpenCode",
                "Could not complete sign-in. Return to ModelSeed OpenCode and try again.",
            ),
        };
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
             <style>body{{margin:0;min-height:100vh;display:grid;place-items:center;font-family:system-ui,sans-serif;background:#0e1110;color:#eef3ef}}\
             .c{{max-width:440px;margin:24px;padding:28px 32px;border-radius:14px;background:#161b18;border:1px solid #26302a}}\
             h1{{margin:0 0 10px;font-size:20px}}p{{margin:0;font-size:14px;line-height:1.6;color:#9eb0a5}}</style>\
             </head><body><div class=\"c\"><h1>{title}</h1><p>{body}</p></div></body></html>"
        )
    }

    pub fn run_browser_oauth(
        provider: OAuthProvider,
        lang: Lang,
        cancel: Arc<AtomicBool>,
        on_url: impl FnOnce(String),
    ) -> Result<StoredAccount, ApiError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|_| ApiError::new(500, "service_unavailable"))?;
        let port = listener
            .local_addr()
            .map_err(|_| ApiError::new(500, "service_unavailable"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|_| ApiError::new(500, "service_unavailable"))?;

        let (verifier, challenge) = create_pkce_pair();
        let state = create_oauth_state();
        let login_url = format!(
            "{CONSOLE_ORIGIN}/api/installer/desktop/login?provider={}&port={port}&state={state}&challenge={challenge}&platform={}&app=opencode&lng={}",
            provider.as_str(),
            desktop_platform(),
            lang.code()
        );
        on_url(login_url);

        let deadline = Instant::now() + OAUTH_TIMEOUT;
        while Instant::now() < deadline {
            if cancel.load(Ordering::Acquire) {
                return Err(ApiError::new(499, "cancelled"));
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
                    let mut buf = [0_u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let target = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("");
                    if let Ok(parsed) = url::Url::parse(&format!("http://127.0.0.1{target}"))
                        && parsed.path() == "/modelseed/callback"
                    {
                        let mut got_state = String::new();
                        let mut got_code = String::new();
                        for (k, v) in parsed.query_pairs() {
                            if k == "state" {
                                got_state = v.into_owned();
                            } else if k == "code" {
                                got_code = v.into_owned();
                            }
                        }
                        let ok = got_state == state
                            && got_code.len() == 43
                            && is_valid_id(&got_code);
                        let html = callback_html(ok, lang);
                        let status_line = if ok { "200 OK" } else { "400 Bad Request" };
                        let reply = format!(
                            "HTTP/1.1 {status_line}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                            html.len()
                        );
                        stream.write_all(reply.as_bytes()).ok();
                        stream.flush().ok();
                        if ok {
                            return exchange_desktop(&got_code, &verifier);
                        }
                    } else {
                        stream
                            .write_all(
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            )
                            .ok();
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(60));
                }
                Err(_) => return Err(ApiError::new(500, "service_unavailable")),
            }
        }
        Err(ApiError::new(408, "session_expired"))
    }
}

#[cfg(target_arch = "wasm32")]
mod native {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use crate::api::ApiError;
    use crate::i18n::Lang;
    use crate::types::{OAuthProvider, StoredAccount};

    pub fn password_login(_u: &str, _p: &str) -> Result<serde_json::Value, ApiError> {
        Err(ApiError::new(501, "service_unavailable"))
    }
    pub fn verify_2fa(_f: &str, _c: &str) -> Result<serde_json::Value, ApiError> {
        Err(ApiError::new(501, "service_unavailable"))
    }
    pub fn authorize_from_bundle(_b: &serde_json::Value) -> Result<StoredAccount, ApiError> {
        Err(ApiError::new(501, "service_unavailable"))
    }
    pub fn revoke_device(_a: &mut StoredAccount) {}
    pub fn run_browser_oauth(
        _p: OAuthProvider,
        _l: Lang,
        _c: Arc<AtomicBool>,
        _on_url: impl FnOnce(String),
    ) -> Result<StoredAccount, ApiError> {
        Err(ApiError::new(501, "service_unavailable"))
    }
}

pub use native::{
    authorize_from_bundle, password_login, revoke_device, run_browser_oauth, verify_2fa,
};
