//! Desktop host adapter for `opencode-feature-modelseed` (`features/modelseed`).

#![forbid(unsafe_code)]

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
