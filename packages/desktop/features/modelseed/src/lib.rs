//! ModelSeed desktop integration feature crate:
//! - Account sign-in (PKCE browser OAuth + email/password + 2FA)
//! - Zero-config `api_key`, `base_url` (Global / RU / Auto), and live models sync to `opencode.json`
//! - Live balance (credits + ₽/$), today's spend, 7-day model usage & cache hit rate HUD
//! - Built-in Alice AI support assistant with threads, action cards, and redacted diagnostics

#![forbid(unsafe_code)]

pub mod alice_api;
pub mod alice_controller;
pub mod api;
pub mod config_sync;
pub mod controller;
pub mod i18n;
pub mod oauth;
pub mod store;
pub mod types;
pub mod view;
pub mod view_tabs;

pub use store::runtime_credentials;
pub use types::{
    ApiRouteMode, AuthPhase, CONSOLE_ORIGIN, GLOBAL_API_ORIGIN, ModelEntry, ModelseedHost,
    ModelseedState, ModelseedStats, ModelseedTab, OAuthProvider, OVERLAY_ID, RU_API_ORIGIN,
    RuntimeCredentials,
};
