//! Desktop host adapter for `opencode-feature-modelseed` (`features/modelseed`).

#![deny(unsafe_code)]

use opencode_feature_modelseed::{
    ModelseedHost, ModelseedState, ModelseedTab, OVERLAY_ID, controller, view,
};
use opencode_kernel::{CommandEntry, Feature, KernelBuilder, OverlayRegistration, Slot};
use opencode_ui::palette::Pal;
use rune::{El, Tx};

use crate::App;

pub(crate) static MODELSEED: Slot<ModelseedState> = Slot::new();

impl ModelseedHost for App {
    fn modelseed(&self) -> &ModelseedState {
        self.kernel.slots.get(&MODELSEED)
    }

    fn modelseed_mut(&mut self) -> &mut ModelseedState {
        self.kernel.slots.get_mut(&MODELSEED)
    }

    fn open_external(&mut self, url: &str, tx: &mut Tx) {
        crate::open_in::open_external(tx, url);
    }

    fn app_version(&self) -> &'static str {
        crate::updater::build_version()
    }
}

/// Untracked slot version for sidebar cache stamps.
pub(crate) fn version_untracked(s: &App) -> u64 {
    s.kernel.slots.version(&MODELSEED)
}

/// Persistent sidebar footer HUD card (live balance, today's spend, Stats & Alice shortcuts).
pub(crate) fn sidebar_card(s: &App, p: &Pal) -> El {
    view::sidebar_card(s, p)
}

/// Compact titlebar chip (balance + Alice shortcut, or Sign In button when signed out).
pub(crate) fn titlebar_chip(s: &App, p: &Pal) -> El {
    view::titlebar_chip(s, p)
}

/// Kernel feature registration for ModelSeed account, usage HUD, config sync, and Alice AI.
pub struct ModelseedFeature;

impl Feature<App> for ModelseedFeature {
    fn id(&self) -> &'static str {
        "feature.modelseed"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&MODELSEED);
        builder.schedule(crate::tick::stage::INGEST_LOCAL, "modelseed.poll", |s, _, tx| {
            controller::poll(s, tx)
        });
        builder.register_overlay(
            OverlayRegistration::<App>::new(OVERLAY_ID)
                .with_is_open(|s| s.kernel.slots.get(&MODELSEED).modal_open)
                .with_render(crate::overlays::layer::DIALOG, |s, cx| {
                    let p = crate::palette::pal(s.dark(cx));
                    view::layer(s, &p, cx)
                })
                .above(crate::mcp::OVERLAY_ID)
                .with_key(|s, ev, tx| view::key(s, ev, tx))
                .with_dismiss(|s, tx| controller::close_modal(s, tx)),
        );
        builder.add_command(
            CommandEntry::<App>::new(
                "modelseed.account",
                "ModelSeed: Account & API",
                crate::commands::order::MODELSEED_ACCOUNT,
                |s, tx| controller::open_modal(s, ModelseedTab::Account, tx),
            )
            .slash("modelseed"),
        );
        builder.add_command(
            CommandEntry::<App>::new(
                "modelseed.stats",
                "ModelSeed: Usage Stats",
                crate::commands::order::MODELSEED_STATS,
                |s, tx| controller::open_modal(s, ModelseedTab::Stats, tx),
            ),
        );
        builder.add_command(
            CommandEntry::<App>::new(
                "modelseed.alice",
                "ModelSeed: Ask Alice AI",
                crate::commands::order::MODELSEED_ALICE,
                |s, tx| controller::open_modal(s, ModelseedTab::Alice, tx),
            )
            .slash("alice"),
        );
        builder.add_command(
            CommandEntry::<App>::new(
                "modelseed.sync",
                "ModelSeed: Sync API & Models",
                crate::commands::order::MODELSEED_SYNC,
                |s, tx| controller::sync_config_now(s, tx),
            ),
        );
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "stories"))]
mod stories {
    use opencode_feature_modelseed::types::{
        AliceActionCard, AliceMessage, AliceThreadSummary, ApiRouteMode, AuthPhase, ModelEntry,
        ModelUsageRow, ModelseedSession, ModelseedStats, ModelseedTab, RU_API_ORIGIN,
        StoredAccount, UserSummary,
    };

    use super::*;

    fn seed_signed_in(s: &mut App, tab: ModelseedTab, open_modal: bool) {
        crate::scenes::open_settled(s);
        let st = s.modelseed_mut();
        st.bootstrapped = true;
        st.phase = AuthPhase::SignedIn;
        st.modal_open = open_modal;
        st.tab = tab;
        st.active_api_origin = RU_API_ORIGIN.to_owned();
        st.settings.route_mode = ApiRouteMode::Auto;
        st.config_synced = true;
        st.config_path = r"C:\Users\dev\.config\opencode\opencode.json".to_owned();
        st.account = Some(StoredAccount {
            device_id: "dev_story_preview".to_owned(),
            api_key: "sk-story00preview00000000000000009a4f".to_owned(),
            key_expires_at: 1_830_000_000,
            pending_ack: None,
            selected_model: Some("DeepSeek-V4.1-Flash-1214".to_owned()),
            session: ModelseedSession {
                access_token: "story_preview_token".to_owned(),
                refresh_token: "story_preview_refresh".to_owned(),
                access_expires_at: 1_830_000_000,
                session_id: "sid_story".to_owned(),
                session_expires_at: 1_830_000_000,
                user_id: 1001,
            },
        });
        st.user = UserSummary {
            id: 1001,
            name: "Alexey Dev".to_owned(),
            email: "alexey@example.invalid".to_owned(),
        };
        st.models = vec![
            ModelEntry { id: "DeepSeek-V4.1-Flash-1214".into(), family: "DeepSeek".into(), ..Default::default() },
            ModelEntry { id: "claude-sonnet-5-6".into(), family: "Claude".into(), ..Default::default() },
            ModelEntry { id: "gpt-6.3-astra".into(), family: "GPT / Codex".into(), ..Default::default() },
            ModelEntry { id: "gemini-4-neon".into(), family: "Gemini".into(), ..Default::default() },
        ];
        st.stats = Some(ModelseedStats {
            total_credits: 12_480.0,
            plan_credits: 5_000.0,
            topup_credits: 7_480.0,
            today_used_credits: 342.5,
            today_requests: 29,
            total_used_credits: 4_810.0,
            rub_per_usd: Some(88.5),
            calls_7d: 186,
            tokens_7d: 2_480_000,
            credits_7d: 1_940.0,
            cache_read_tokens_7d: 1_620_000,
            cache_hit_pct: Some(74.8),
            models_7d: vec![
                ModelUsageRow { model_name: "claude-sonnet-5-6".into(), calls: 64, tokens: 980_000, credits: 1_120.0 },
                ModelUsageRow { model_name: "DeepSeek-V4.1-Flash-1214".into(), calls: 78, tokens: 1_040_000, credits: 310.0 },
                ModelUsageRow { model_name: "gpt-6.3-astra".into(), calls: 26, tokens: 290_000, credits: 320.0 },
                ModelUsageRow { model_name: "gemini-4-neon".into(), calls: 18, tokens: 170_000, credits: 190.0 },
            ],
            subscriptions: Vec::new(),
            updated_at_ms: 1_798_480_000_000,
        });
        st.alice_threads = vec![
            AliceThreadSummary { id: "th_setup".into(), title: "OpenCode Setup".into(), updated_at: 1_798_480_000 },
            AliceThreadSummary { id: "th_billing".into(), title: "Top-up & SBP".into(), updated_at: 1_798_470_000 },
        ];
        st.alice_active_thread = Some("th_setup".into());
        st.alice_messages = vec![
            AliceMessage {
                id: "m1".into(),
                role: "user".into(),
                content: "Can you verify my OpenCode gateway route and check if prompt caching is active for DeepSeek and Gemini?".into(),
                action_cards: Vec::new(),
            },
            AliceMessage {
                id: "m2".into(),
                role: "assistant".into(),
                content: "Your ModelSeed OpenCode client is connected via https://ruapi.modelseed.dev/v1 with 35 models synced. Prompt cache hit rate over the last 7 days is 74.8% (1.6M cached tokens). You can run a live redacted network diagnostic below anytime.".into(),
                action_cards: vec![AliceActionCard {
                    card_type: "run_diagnostic".into(),
                    card_id: "card_diag_1".into(),
                    label: "Run Diagnostics".into(),
                    summary: "Check console, global-api, and ru-api latency (no keys sent)".into(),
                    checkout_url: None,
                    amount_usd: None,
                    approx_rub: None,
                    key_name: None,
                    unlimited_quota: true,
                    limit_usd: None,
                    ttl_days: None,
                    models: Vec::new(),
                    done_note: None,
                }],
            },
        ];
    }

    rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
        ("modelseed-sidebar", |s| {
            seed_signed_in(s, ModelseedTab::Account, false);
            crate::scenes::side_tabs(s);
        }),
        ("modelseed-account", |s| {
            seed_signed_in(s, ModelseedTab::Account, true);
        }),
        ("modelseed-stats", |s| {
            seed_signed_in(s, ModelseedTab::Stats, true);
        }),
        ("modelseed-alice", |s| {
            seed_signed_in(s, ModelseedTab::Alice, true);
        }),
    ]);
}
