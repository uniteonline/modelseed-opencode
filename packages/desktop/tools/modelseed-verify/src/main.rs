//! Standalone verification suite for ModelSeed OpenCode invariants.
//! Runs outside workspace feature crates to satisfy OpenCode's arch-check Rule 7.

#![forbid(unsafe_code)]

use opencode_feature_modelseed::{
    alice_api, api, config_sync, i18n,
    types::{ModelEntry, mask_key},
};
use rune_update::feed::{CheckCtx, FeedOutcome, StaticJsonFeed};
use rune_update::model::{BuildChannel, InstallKind, TargetArch, TargetOs, TargetPlatform};
use rune_update::transport::{HttpRequest, HttpResponse, Transport, TransportError};
use serde_json::{Map, Value, json};

struct NoopTransport;

impl Transport for NoopTransport {
    fn get(&self, _req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        Err(TransportError::Network("offline verify".to_owned()))
    }
}

fn verify_pkce_and_tokens() {
    let (v1, c1) = api::create_pkce_pair();
    let (v2, c2) = api::create_pkce_pair();
    assert_eq!(v1.len(), 43, "PKCE verifier must be 43 base64url chars");
    assert_eq!(c1.len(), 64, "PKCE challenge must be 64 lowercase hex chars");
    assert!(
        c1.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "challenge must be lowercase hex"
    );
    assert_ne!(v1, v2, "verifiers must be unique");
    assert_ne!(c1, c2, "challenges must be unique");

    let s1 = api::create_oauth_state();
    let s2 = api::create_oauth_state();
    assert_eq!(s1.len(), 43);
    assert_ne!(s1, s2);
    assert!(api::is_valid_token_text(&v1));
    assert!(!api::is_valid_token_text("bad token\n"));
    assert!(api::is_valid_id("dev_abc-123"));
    assert!(!api::is_valid_id("bad/id"));

    let masked = mask_key("ms-test-1234567890abcdef1234");
    assert!(masked.starts_with("ms-test"));
    assert!(masked.ends_with("1234"));
    assert!(!masked.contains("567890abcdef"));
}

fn verify_opencode_config_merge_and_redact() {
    let existing_val = json!({
        "theme": "opencode-dark",
        "provider": {
            "openai": {
                "name": "Custom OpenAI",
                "settings": { "baseURL": "https://example.invalid/v1" }
            }
        },
        "mcp": { "local": { "type": "local" } }
    });
    let existing: Map<String, Value> = existing_val.as_object().cloned().unwrap_or_default();
    let models = vec![
        ModelEntry {
            id: "claude-sonnet-5-6".to_owned(),
            family: "Claude".to_owned(),
        },
        ModelEntry {
            id: "deepseek-v4.1-flash-1214".to_owned(),
            family: "DeepSeek".to_owned(),
        },
        ModelEntry {
            id: "text-embedding-3-large".to_owned(),
            family: "Other".to_owned(),
        },
    ];
    let merged = config_sync::merge_modelseed_provider(
        existing,
        "ms-local-unit-test-placeholder",
        "https://ruapi.modelseed.dev/v1",
        &models,
    );

    assert_eq!(merged["theme"], "opencode-dark", "existing theme preserved");
    assert_eq!(
        merged["provider"]["openai"]["name"], "Custom OpenAI",
        "existing user provider preserved"
    );
    assert!(merged["mcp"]["local"].is_object(), "existing mcp preserved");
    assert_eq!(
        merged["provider"]["modelseed"]["package"],
        "@ai-sdk/openai-compatible"
    );
    assert_eq!(
        merged["provider"]["modelseed"]["settings"]["baseURL"],
        "https://ruapi.modelseed.dev/v1"
    );
    assert_eq!(
        merged["provider"]["modelseed"]["settings"]["apiKey"],
        "ms-local-unit-test-placeholder"
    );
    assert!(
        merged["provider"]["modelseed"]["models"]["claude-sonnet-5-6"].is_object(),
        "chat model included"
    );
    assert!(
        merged["provider"]["modelseed"]["models"]["deepseek-v4.1-flash-1214"].is_object(),
        "deepseek chat model included"
    );
    assert!(
        merged["provider"]["modelseed"]["models"]["text-embedding-3-large"].is_null(),
        "embedding model filtered out"
    );
    assert_eq!(merged["model"], "modelseed/claude-sonnet-5-6");

    let cleaned =
        config_sync::redact_modelseed_provider(merged.as_object().cloned().unwrap_or_default());
    assert!(cleaned["provider"]["modelseed"].is_null(), "modelseed removed");
    assert!(cleaned["model"].is_null(), "modelseed default model cleared");
    assert_eq!(cleaned["theme"], "opencode-dark", "user theme untouched");
    assert_eq!(
        cleaned["provider"]["openai"]["name"], "Custom OpenAI",
        "user provider untouched"
    );
}

fn verify_currency_and_diagnostics() {
    let ru_fiat = i18n::format_fiat(1000.0, Some(90.0), i18n::Lang::Ru);
    assert!(ru_fiat.contains('₽'), "RU fiat should show ₽, got {ru_fiat}");
    let en_fiat = i18n::format_fiat(1000.0, Some(90.0), i18n::Lang::En);
    assert!(en_fiat.contains('$'), "EN fiat should show $, got {en_fiat}");
    assert_eq!(i18n::format_compact_count(0), "0");
    assert_eq!(i18n::format_compact_count(1_500), "1.5K");
    assert_eq!(i18n::format_compact_count(2_340_000), "2.3M");

    let diag = alice_api::build_redacted_diagnostics(
        i18n::Lang::Ru,
        "2.6.7",
        "https://ruapi.modelseed.dev",
        "auto",
        42,
        true,
    );
    assert!(diag.contains("2.6.7"));
    assert!(diag.contains("https://ruapi.modelseed.dev"));
    assert!(!diag.contains("sk-"), "diagnostics must never contain sk- keys");
    assert!(!diag.contains("Bearer"), "diagnostics must never contain Bearer tokens");
}

fn verify_updater_static_json_feed() {
    let feed = StaticJsonFeed::new("https://modelseed.dev/downloads/releases/opencode-update.json")
        .with_expected_identity("modelseed-opencode", "desktop", "stable");

    let manifest = r#"{
        "schema": 1,
        "app": "modelseed-opencode",
        "artifact": "desktop",
        "channel": "stable",
        "sequence": 1798500000,
        "release": {
            "version": "2.6.8",
            "rollout_percent": 100,
            "targets": {
                "windows-x64-zst": {
                    "url": "https://modelseed.dev/downloads/releases/modelseed-opencode-2.6.8-windows-x64.tar.zst",
                    "size": 95123456,
                    "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                },
                "windows-x64-setup": {
                    "url": "https://modelseed.dev/downloads/releases/modelseed-opencode-2.6.8-windows-x64.exe",
                    "size": 96123456,
                    "sha256": "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"
                }
            }
        }
    }"#;

    let preferred = ["windows-x64-zst", "windows-x64"];
    let platform = TargetPlatform {
        os: TargetOs::Windows,
        arch: TargetArch::X86_64,
        install: InstallKind::WindowsThinBundle,
    };

    let transport = NoopTransport;
    let ctx_old = CheckCtx {
        transport: &transport,
        current_version: "2.6.7",
        installed_sha256: None,
        build_channel: BuildChannel::Stable,
        feed_channel: "stable",
        platform,
        preferred_targets: &preferred,
        rollout_bucket: 0,
        cache: None,
    };
    let outcome = feed
        .parse_body(manifest, &ctx_old, false)
        .expect("valid manifest must parse");
    match outcome {
        FeedOutcome::Available(cand) => {
            assert_eq!(cand.offer.version, "2.6.8");
            assert_eq!(cand.target_key, "windows-x64-zst");
            let payload = cand.offer.payload.expect("payload present");
            assert_eq!(
                payload.url,
                "https://modelseed.dev/downloads/releases/modelseed-opencode-2.6.8-windows-x64.tar.zst"
            );
            assert_eq!(payload.size, 95_123_456);
        }
        other => panic!("expected Available, got {other:?}"),
    }

    let ctx_same = CheckCtx {
        current_version: "2.6.8",
        ..ctx_old
    };
    let outcome_same = feed
        .parse_body(manifest, &ctx_same, false)
        .expect("same version must parse");
    assert!(
        matches!(outcome_same, FeedOutcome::UpToDate),
        "expected UpToDate, got {outcome_same:?}"
    );

    let ext = feed.external_artifact_url_from_body(manifest, "windows-x64-setup");
    assert_eq!(
        ext.as_deref(),
        Some("https://modelseed.dev/downloads/releases/modelseed-opencode-2.6.8-windows-x64.exe")
    );
}

fn main() {
    verify_pkce_and_tokens();
    verify_opencode_config_merge_and_redact();
    verify_currency_and_diagnostics();
    verify_updater_static_json_feed();
    println!("modelseed-verify: ALL CHECKS PASSED");
}
