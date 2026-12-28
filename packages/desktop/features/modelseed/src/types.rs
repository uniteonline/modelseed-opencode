//! Domain models, host boundary, and tracked state for ModelSeed integration.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use opencode_kernel::{AppEnv, AppFeedback, AppOverlays};
use rune::{TextEdit, Tx};

pub const CONSOLE_ORIGIN: &str = "https://console.modelseed.dev";
pub const WEB_ORIGIN: &str = "https://modelseed.dev";
pub const GLOBAL_API_ORIGIN: &str = "https://api.modelseed.dev";
pub const RU_API_ORIGIN: &str = "https://ruapi.modelseed.dev";

pub const OVERLAY_ID: &str = "overlay.modelseed";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ApiRouteMode {
    #[default]
    Auto,
    Global,
    Ru,
}

impl ApiRouteMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Global => "global",
            Self::Ru => "ru",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "global" => Self::Global,
            "ru" => Self::Ru,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OAuthProvider {
    Google,
    Github,
    Yandex,
    Telegram,
    Account,
}

impl OAuthProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Github => "github",
            Self::Yandex => "yandex",
            Self::Telegram => "telegram",
            Self::Account => "account",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModelseedTab {
    #[default]
    Account,
    Stats,
    Alice,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthPhase {
    #[default]
    Checking,
    SignedOut,
    WaitingBrowser(OAuthProvider),
    SubmittingPassword,
    Verify2fa,
    SignedIn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelseedSession {
    pub access_token: String,
    pub refresh_token: String,
    pub access_expires_at: i64,
    pub session_id: String,
    pub session_expires_at: i64,
    pub user_id: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredAccount {
    pub device_id: String,
    pub api_key: String,
    pub key_expires_at: i64,
    pub session: ModelseedSession,
    pub pending_ack: Option<String>,
    pub selected_model: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelseedSettings {
    pub route_mode: ApiRouteMode,
    pub dismissed_welcome: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeCredentials {
    pub api_key: String,
    pub api_origin: String,
    pub openai_base_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserSummary {
    pub id: i64,
    pub name: String,
    pub email: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubscriptionSummary {
    pub id: i64,
    pub plan_title: String,
    pub remaining_credits: f64,
    pub total_credits: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelUsageRow {
    pub model_name: String,
    pub calls: u64,
    pub tokens: u64,
    pub credits: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelseedStats {
    pub total_credits: f64,
    pub plan_credits: f64,
    pub topup_credits: f64,
    pub today_used_credits: f64,
    pub today_requests: u64,
    pub total_used_credits: f64,
    pub rub_per_usd: Option<f64>,
    pub calls_7d: u64,
    pub tokens_7d: u64,
    pub credits_7d: f64,
    pub cache_read_tokens_7d: u64,
    pub cache_hit_pct: Option<f64>,
    pub models_7d: Vec<ModelUsageRow>,
    pub subscriptions: Vec<SubscriptionSummary>,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelCostPerMillion {
    pub input: f64,
    pub output: f64,
    pub cache_read: Option<f64>,
    pub cache_write: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
    pub family: String,
    pub context_length: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub input_modalities: Vec<String>,
    pub output_modalities: Vec<String>,
    pub supports_tools: bool,
    pub supports_reasoning: bool,
    pub reasoning_efforts: Vec<String>,
    pub cost: Option<ModelCostPerMillion>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AliceActionCard {
    pub card_type: String,
    pub card_id: String,
    pub label: String,
    pub summary: String,
    pub checkout_url: Option<String>,
    pub amount_usd: Option<f64>,
    pub approx_rub: Option<f64>,
    pub key_name: Option<String>,
    pub unlimited_quota: bool,
    pub limit_usd: Option<f64>,
    pub ttl_days: Option<i64>,
    pub models: Vec<String>,
    pub done_note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AliceMessage {
    pub id: String,
    pub role: String,
    pub content: String,
    pub action_cards: Vec<AliceActionCard>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AliceThreadSummary {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug)]
pub enum WorkerEvent {
    Hydrated {
        account: StoredAccount,
        user: UserSummary,
        stats: ModelseedStats,
        models: Vec<ModelEntry>,
        active_api_origin: String,
        config_synced: bool,
        config_path: String,
    },
    SignedOut {
        message: Option<String>,
    },
    AuthFailed {
        message: String,
        allow_browser_fallback: bool,
    },
    Need2fa {
        flow_token: String,
    },
    BrowserUrlReady {
        url: String,
    },
    OverviewUpdated {
        user: UserSummary,
        stats: ModelseedStats,
        models: Vec<ModelEntry>,
        active_api_origin: String,
        config_synced: bool,
        config_path: String,
        account_updated: Option<StoredAccount>,
    },
    OverviewFailed {
        unauthorized: bool,
        message: String,
    },
    ConfigSynced {
        ok: bool,
        path: String,
        model_count: usize,
        error: Option<String>,
    },
    AliceThreadsLoaded {
        enabled: bool,
        support_email: String,
        threads: Vec<AliceThreadSummary>,
        error: Option<String>,
    },
    AliceThreadOpened {
        thread_id: String,
        messages: Vec<AliceMessage>,
        error: Option<String>,
    },
    AliceReplied {
        thread_id: String,
        reply: String,
        action_cards: Vec<AliceActionCard>,
        error: Option<String>,
    },
    AliceKeyCreated {
        card_id: String,
        key: Option<String>,
        error: Option<String>,
    },
    AliceDiagnosticDone {
        card_id: String,
        report: String,
    },
}

pub struct ModelseedState {
    pub modal_open: bool,
    pub tab: ModelseedTab,
    pub phase: AuthPhase,
    pub account: Option<StoredAccount>,
    pub settings: ModelseedSettings,
    pub active_api_origin: String,
    pub user: UserSummary,
    pub stats: Option<ModelseedStats>,
    pub stats_stale: bool,
    pub refreshing: bool,
    pub models: Vec<ModelEntry>,
    pub config_synced: bool,
    pub config_path: String,
    pub status_message: Option<String>,
    pub allow_browser_fallback: bool,
    pub pending_2fa_flow: Option<String>,
    pub oauth_cancel: Option<Arc<AtomicBool>>,

    pub username_input: TextEdit,
    pub password_input: TextEdit,
    pub code_input: TextEdit,

    pub alice_enabled: bool,
    pub alice_support_email: String,
    pub alice_threads: Vec<AliceThreadSummary>,
    pub alice_active_thread: Option<String>,
    pub alice_messages: Vec<AliceMessage>,
    pub alice_input: TextEdit,
    pub alice_sending: bool,
    pub alice_loading_threads: bool,
    pub alice_include_diag: bool,
    pub alice_error: Option<String>,

    pub bootstrapped: bool,
    pub last_refresh_ms: i64,
    pub tx: mpsc::Sender<WorkerEvent>,
    pub rx: mpsc::Receiver<WorkerEvent>,
}

impl Default for ModelseedState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            modal_open: false,
            tab: ModelseedTab::Account,
            phase: AuthPhase::Checking,
            account: None,
            settings: ModelseedSettings::default(),
            active_api_origin: GLOBAL_API_ORIGIN.to_owned(),
            user: UserSummary::default(),
            stats: None,
            stats_stale: false,
            refreshing: false,
            models: Vec::new(),
            config_synced: false,
            config_path: String::new(),
            status_message: None,
            allow_browser_fallback: false,
            pending_2fa_flow: None,
            oauth_cancel: None,
            username_input: TextEdit::new(""),
            password_input: TextEdit::new(""),
            code_input: TextEdit::new(""),
            alice_enabled: true,
            alice_support_email: "admin@modelseed.dev".to_owned(),
            alice_threads: Vec::new(),
            alice_active_thread: None,
            alice_messages: Vec::new(),
            alice_input: TextEdit::new(""),
            alice_sending: false,
            alice_loading_threads: false,
            alice_include_diag: false,
            alice_error: None,
            bootstrapped: false,
            last_refresh_ms: 0,
            tx,
            rx,
        }
    }
}

impl ModelseedState {
    pub fn is_signed_in(&self) -> bool {
        self.phase == AuthPhase::SignedIn && self.account.is_some()
    }

    pub fn openai_base_url(&self) -> String {
        format!("{}/v1", self.active_api_origin.trim_end_matches('/'))
    }

    pub fn masked_api_key(&self) -> String {
        match &self.account {
            Some(acc) => mask_key(&acc.api_key),
            None => String::new(),
        }
    }
}

pub fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 12 {
        return "sk-••••••••".to_owned();
    }
    let head: String = chars[..7].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••{tail}")
}

/// Object-safe host boundary implemented by `apps/desktop`'s `App`.
pub trait ModelseedHost: AppEnv + AppFeedback + AppOverlays {
    fn modelseed(&self) -> &ModelseedState;
    fn modelseed_mut(&mut self) -> &mut ModelseedState;
    fn open_external(&mut self, url: &str, tx: &mut Tx);
    fn app_version(&self) -> &'static str;
}
