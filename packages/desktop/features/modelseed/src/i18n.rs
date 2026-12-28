//! Trilingual RU / EN / ZH copy and currency formatting for ModelSeed OpenCode.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
    Zh,
}

impl Lang {
    pub fn current() -> Self {
        let id = opencode_i18n::locale().id().to_ascii_lowercase();
        if id.starts_with("ru") {
            Self::Ru
        } else if id.starts_with("zh") {
            Self::Zh
        } else {
            Self::En
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::En => "en",
            Self::Zh => "zh",
        }
    }
}

pub struct CopyText {
    pub title: &'static str,
    pub subtitle_signed_out: &'static str,
    pub sign_in_btn: &'static str,
    pub sign_in_short: &'static str,
    pub tab_account: &'static str,
    pub tab_stats: &'static str,
    pub tab_alice: &'static str,
    pub oauth_google: &'static str,
    pub oauth_yandex: &'static str,
    pub oauth_github: &'static str,
    pub oauth_telegram: &'static str,
    pub oauth_browser: &'static str,
    pub or_password: &'static str,
    pub email_placeholder: &'static str,
    pub password_placeholder: &'static str,
    pub code_placeholder: &'static str,
    pub submit_login: &'static str,
    pub verify_2fa: &'static str,
    pub cancel_browser: &'static str,
    pub waiting_browser: &'static str,
    pub checking_session: &'static str,
    pub balance_label: &'static str,
    pub today_label: &'static str,
    pub credits_unit: &'static str,
    pub calls_7d_label: &'static str,
    pub tokens_7d_label: &'static str,
    pub cache_hit_label: &'static str,
    pub top_models_title: &'static str,
    pub no_usage_yet: &'static str,
    pub api_key_label: &'static str,
    pub base_url_label: &'static str,
    pub route_label: &'static str,
    pub route_auto: &'static str,
    pub route_global: &'static str,
    pub route_ru: &'static str,
    pub synced_models: &'static str,
    pub config_path_label: &'static str,
    pub copy_btn: &'static str,
    pub copied_toast: &'static str,
    pub sync_now: &'static str,
    pub refresh_btn: &'static str,
    pub top_up_btn: &'static str,
    pub console_btn: &'static str,
    pub sign_out_btn: &'static str,
    pub alice_title: &'static str,
    pub alice_placeholder: &'static str,
    pub alice_send: &'static str,
    pub alice_new_chat: &'static str,
    pub alice_attach_diag: &'static str,
    pub alice_empty: &'static str,
    pub alice_thinking: &'static str,
    pub alice_open_payment: &'static str,
    pub alice_create_key: &'static str,
    pub alice_run_diag: &'static str,
    pub close_btn: &'static str,
    pub stats_short: &'static str,
    pub alice_short: &'static str,
    pub connected_badge: &'static str,
    pub offline_badge: &'static str,
    pub err_empty_creds: &'static str,
    pub err_network: &'static str,
    pub err_browser_required: &'static str,
    pub err_admin_forbidden: &'static str,
    pub err_session_expired: &'static str,
    pub err_invalid_creds: &'static str,
}

pub fn copy(lang: Lang) -> &'static CopyText {
    match lang {
        Lang::Ru => &RU,
        Lang::Zh => &ZH,
        Lang::En => &EN,
    }
}

static RU: CopyText = CopyText {
    title: "ModelSeed OpenCode",
    subtitle_signed_out: "Войдите в Modelseed — API-ключ, Base URL и все модели настроятся автоматически.",
    sign_in_btn: "Войти в ModelSeed",
    sign_in_short: "Войти",
    tab_account: "Аккаунт и API",
    tab_stats: "Статистика",
    tab_alice: "Алиса",
    oauth_google: "Google",
    oauth_yandex: "Яндекс ID",
    oauth_github: "GitHub",
    oauth_telegram: "Telegram",
    oauth_browser: "Войти через браузер",
    or_password: "Или по почте и паролю",
    email_placeholder: "Email или логин",
    password_placeholder: "Пароль",
    code_placeholder: "Код 2FA",
    submit_login: "Войти",
    verify_2fa: "Подтвердить",
    cancel_browser: "Отменить",
    waiting_browser: "Завершите вход в открывшемся окне браузера…",
    checking_session: "Проверка подключения ModelSeed…",
    balance_label: "Баланс",
    today_label: "Сегодня",
    credits_unit: "кр.",
    calls_7d_label: "Запросы (7д)",
    tokens_7d_label: "Токены (7д)",
    cache_hit_label: "Кэш-хит",
    top_models_title: "Расход по моделям (7 дней)",
    no_usage_yet: "За последние 7 дней вызовов моделей пока нет.",
    api_key_label: "API-ключ",
    base_url_label: "Base URL",
    route_label: "Маршрут API",
    route_auto: "Авто",
    route_global: "Global",
    route_ru: "RU",
    synced_models: "Синхронизировано моделей",
    config_path_label: "Конфиг OpenCode",
    copy_btn: "Копировать",
    copied_toast: "Скопировано в буфер обмена",
    sync_now: "Синхронизировать opencode.json",
    refresh_btn: "Обновить",
    top_up_btn: "Пополнить",
    console_btn: "Консоль",
    sign_out_btn: "Выйти",
    alice_title: "Алиса — ИИ-поддержка ModelSeed",
    alice_placeholder: "Спросите Алису про модели, баланс, оплату или ошибки…",
    alice_send: "Отправить",
    alice_new_chat: "Новый диалог",
    alice_attach_diag: "Приложить диагностику (без ключей)",
    alice_empty: "Привет! Я Алиса. Помогу с настройкой OpenCode, моделями, балансом и диагностикой.",
    alice_thinking: "Алиса печатает…",
    alice_open_payment: "Открыть оплату",
    alice_create_key: "Создать API-ключ",
    alice_run_diag: "Запустить диагностику",
    close_btn: "Закрыть",
    stats_short: "Статистика",
    alice_short: "Алиса",
    connected_badge: "Подключено",
    offline_badge: "Офлайн",
    err_empty_creds: "Введите логин и пароль.",
    err_network: "Нет связи с сервером ModelSeed. Проверьте сеть и попробуйте снова.",
    err_browser_required: "Продолжите вход через браузер (Google, Яндекс, GitHub или Telegram).",
    err_admin_forbidden: "Аккаунты администратора нельзя привязать к приложению.",
    err_session_expired: "Сессия истекла. Войдите снова.",
    err_invalid_creds: "Неверный логин, пароль или код подтверждения.",
};

static ZH: CopyText = CopyText {
    title: "ModelSeed OpenCode",
    subtitle_signed_out: "登录 ModelSeed 账号，自动配置 API Key、Base URL 与全量可用模型。",
    sign_in_btn: "登录 ModelSeed",
    sign_in_short: "登录",
    tab_account: "账号与 API",
    tab_stats: "数据统计",
    tab_alice: "Alice 客服",
    oauth_google: "Google",
    oauth_yandex: "Yandex ID",
    oauth_github: "GitHub",
    oauth_telegram: "Telegram",
    oauth_browser: "浏览器快捷登录",
    or_password: "或使用邮箱/密码登录",
    email_placeholder: "邮箱或用户名",
    password_placeholder: "密码",
    code_placeholder: "2FA 验证码",
    submit_login: "登录",
    verify_2fa: "验证",
    cancel_browser: "取消",
    waiting_browser: "请在浏览器中完成 ModelSeed 授权登录…",
    checking_session: "正在检查 ModelSeed 登录状态…",
    balance_label: "当前余额",
    today_label: "今日消耗",
    credits_unit: "积分",
    calls_7d_label: "7天调用",
    tokens_7d_label: "7天 Tokens",
    cache_hit_label: "缓存命中率",
    top_models_title: "近 7 天模型用量明细",
    no_usage_yet: "近 7 天暂无模型调用记录。",
    api_key_label: "API Key",
    base_url_label: "Base URL",
    route_label: "API 线路",
    route_auto: "自动",
    route_global: "Global",
    route_ru: "RU",
    synced_models: "已同步模型数",
    config_path_label: "OpenCode 配置",
    copy_btn: "复制",
    copied_toast: "已复制到剪贴板",
    sync_now: "立即同步 opencode.json",
    refresh_btn: "刷新",
    top_up_btn: "充值余额",
    console_btn: "控制台",
    sign_out_btn: "退出登录",
    alice_title: "Alice — ModelSeed AI 客服",
    alice_placeholder: "向 Alice 咨询模型、余额、充值或排查报错…",
    alice_send: "发送",
    alice_new_chat: "新对话",
    alice_attach_diag: "附带脱敏诊断信息（不含密钥）",
    alice_empty: "你好！我是 Alice，可以帮你排查 OpenCode 配置、查看余额、创建 Key 或快速充值。",
    alice_thinking: "Alice 正在回复…",
    alice_open_payment: "打开支付链接",
    alice_create_key: "一键创建 API Key",
    alice_run_diag: "运行网络诊断",
    close_btn: "关闭",
    stats_short: "统计",
    alice_short: "Alice",
    connected_badge: "已连接",
    offline_badge: "离线",
    err_empty_creds: "请输入邮箱或用户名和密码。",
    err_network: "无法连接到 ModelSeed 服务器，请检查网络后重试。",
    err_browser_required: "请使用浏览器快捷登录（Google / Yandex / GitHub / Telegram）。",
    err_admin_forbidden: "管理员账号不支持绑定桌面端，请使用普通用户账号登录。",
    err_session_expired: "登录状态已过期，请重新登录。",
    err_invalid_creds: "账号、密码或验证码不正确，请重试。",
};

static EN: CopyText = CopyText {
    title: "ModelSeed OpenCode",
    subtitle_signed_out: "Sign in to ModelSeed to auto-configure your API key, Base URL, and all models.",
    sign_in_btn: "Sign in to ModelSeed",
    sign_in_short: "Sign in",
    tab_account: "Account & API",
    tab_stats: "Usage Stats",
    tab_alice: "Alice AI",
    oauth_google: "Google",
    oauth_yandex: "Yandex ID",
    oauth_github: "GitHub",
    oauth_telegram: "Telegram",
    oauth_browser: "Sign in via Browser",
    or_password: "Or sign in with email & password",
    email_placeholder: "Email or username",
    password_placeholder: "Password",
    code_placeholder: "2FA code",
    submit_login: "Sign in",
    verify_2fa: "Verify",
    cancel_browser: "Cancel",
    waiting_browser: "Finish signing in via the browser window…",
    checking_session: "Checking ModelSeed session…",
    balance_label: "Balance",
    today_label: "Today",
    credits_unit: "cr",
    calls_7d_label: "Calls (7d)",
    tokens_7d_label: "Tokens (7d)",
    cache_hit_label: "Cache Hit",
    top_models_title: "Model Usage (7 days)",
    no_usage_yet: "No model calls recorded in the last 7 days.",
    api_key_label: "API Key",
    base_url_label: "Base URL",
    route_label: "API Route",
    route_auto: "Auto",
    route_global: "Global",
    route_ru: "RU",
    synced_models: "Synced Models",
    config_path_label: "OpenCode Config",
    copy_btn: "Copy",
    copied_toast: "Copied to clipboard",
    sync_now: "Sync opencode.json",
    refresh_btn: "Refresh",
    top_up_btn: "Top Up",
    console_btn: "Console",
    sign_out_btn: "Sign Out",
    alice_title: "Alice — ModelSeed AI Support",
    alice_placeholder: "Ask Alice about models, balance, billing, or errors…",
    alice_send: "Send",
    alice_new_chat: "New Chat",
    alice_attach_diag: "Attach redacted diagnostics (no keys)",
    alice_empty: "Hi! I'm Alice. I can help configure OpenCode, check balance, create keys, or diagnose network issues.",
    alice_thinking: "Alice is replying…",
    alice_open_payment: "Open Checkout",
    alice_create_key: "Create API Key",
    alice_run_diag: "Run Diagnostics",
    close_btn: "Close",
    stats_short: "Stats",
    alice_short: "Alice",
    connected_badge: "Connected",
    offline_badge: "Offline",
    err_empty_creds: "Enter your email/username and password.",
    err_network: "Cannot reach ModelSeed right now. Check your network and try again.",
    err_browser_required: "Please continue with quick browser sign-in (Google, Yandex, GitHub, or Telegram).",
    err_admin_forbidden: "Admin accounts cannot bind desktop clients. Use a regular account.",
    err_session_expired: "Your session expired. Please sign in again.",
    err_invalid_creds: "Invalid credentials or verification code.",
};

pub fn format_credits(credits: f64, lang: Lang) -> String {
    let unit = copy(lang).credits_unit;
    if credits >= 100.0 {
        format!("{:.0} {unit}", credits)
    } else if credits >= 10.0 {
        format!("{:.1} {unit}", credits)
    } else {
        format!("{:.2} {unit}", credits)
    }
}

pub fn format_fiat(credits: f64, rub_per_usd: Option<f64>, lang: Lang) -> String {
    let usd = credits / 1000.0;
    if lang == Lang::Ru
        && let Some(rate) = rub_per_usd.filter(|r| *r > 0.0)
    {
        let rub = usd * rate;
        if rub >= 100.0 {
            return format!("≈{:.0} ₽", rub);
        }
        return format!("≈{:.2} ₽", rub);
    }
    if usd >= 100.0 {
        format!("${:.0}", usd)
    } else {
        format!("${:.2}", usd)
    }
}

pub fn format_compact_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

pub fn map_error(code: &str, lang: Lang) -> (String, bool) {
    let c = copy(lang);
    match code {
        "browser_verification" | "password_disabled" => (c.err_browser_required.to_owned(), true),
        "network_unavailable" => (c.err_network.to_owned(), false),
        "user_account_required" => (c.err_admin_forbidden.to_owned(), false),
        "access_denied" | "session_expired" | "not_connected" => {
            (c.err_session_expired.to_owned(), false)
        }
        _ => (c.err_invalid_creds.to_owned(), false),
    }
}
