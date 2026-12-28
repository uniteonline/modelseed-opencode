//! Zero-config synchronization of ModelSeed provider, API key, Base URL, and live model catalog
//! into OpenCode's global `opencode.json` (watched live by `opencode-cli`).

use serde_json::{Map, Value, json};

use crate::types::ModelEntry;

/// Resolves OpenCode's global `opencode.json` path matching `packages/util/src/global-roots.ts`:
/// `OPENCODE_CONFIG_DIR/opencode.json` -> `XDG_CONFIG_HOME/opencode/opencode.json` -> `$HOME/.config/opencode/opencode.json`.
#[cfg(not(target_arch = "wasm32"))]
pub fn opencode_config_path() -> Option<std::path::PathBuf> {
    if let Some(explicit) = std::env::var_os("OPENCODE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Some(std::path::PathBuf::from(explicit).join("opencode.json"));
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(std::path::PathBuf::from(xdg).join("opencode").join("opencode.json"));
    }
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()));
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty());

    home.map(|h| std::path::PathBuf::from(h).join(".config").join("opencode").join("opencode.json"))
}

#[cfg(target_arch = "wasm32")]
pub fn opencode_config_path() -> Option<std::path::PathBuf> {
    None
}

pub fn classify_model_family(id: &str) -> &'static str {
    let lower = id.to_ascii_lowercase();
    if lower.contains("claude") {
        "Claude"
    } else if lower.starts_with("gpt") || lower.starts_with("o1") || lower.starts_with("o3") || lower.starts_with("o4") || lower.contains("codex") {
        "GPT / Codex"
    } else if lower.contains("deepseek") {
        "DeepSeek"
    } else if lower.contains("gemini") {
        "Gemini"
    } else if lower.contains("qwen") {
        "Qwen"
    } else if lower.contains("glm") {
        "GLM"
    } else if lower.contains("kimi") {
        "Kimi"
    } else if lower.contains("minimax") {
        "MiniMax"
    } else if lower.contains("doubao") || lower.contains("seed") {
        "Doubao"
    } else {
        "Other"
    }
}

fn is_text_chat_model(model: &ModelEntry) -> bool {
    if !model.output_modalities.is_empty() {
        return model.output_modalities.iter().any(|m| m.eq_ignore_ascii_case("text"));
    }
    let lower = model.id.to_ascii_lowercase();
    !(lower.contains("embed")
        || lower.contains("whisper")
        || lower.contains("tts")
        || lower.contains("dall-e")
        || lower.contains("seedream")
        || lower.contains("seedance")
        || lower.contains("imagen")
        || lower.contains("veo")
        || lower.contains("sora")
        || lower.contains("rerank")
        || lower.contains("moderation")
        || lower.contains("audio-transcribe"))
}

fn model_entry_json(model: &ModelEntry) -> Value {
    let mut input_mods: Vec<Value> = model
        .input_modalities
        .iter()
        .filter(|m| matches!(m.as_str(), "text" | "image" | "pdf" | "audio" | "video"))
        .map(|m| Value::String(m.clone()))
        .collect();
    if !input_mods.iter().any(|v| v.as_str() == Some("text")) {
        input_mods.insert(0, Value::String("text".into()));
    }

    let mut caps = Map::new();
    caps.insert("tools".into(), Value::Bool(model.supports_tools));
    caps.insert("input".into(), Value::Array(input_mods));
    caps.insert("output".into(), json!(["text"]));
    if model.supports_reasoning {
        let mut r = Map::new();
        r.insert("supported".into(), Value::Bool(true));
        if !model.reasoning_efforts.is_empty() {
            r.insert("effort".into(), json!(model.reasoning_efforts));
        } else {
            r.insert("toggle".into(), Value::Bool(true));
        }
        caps.insert("reasoning".into(), Value::Object(r));
    }

    let mut entry = Map::new();
    let display_name = if model.name.trim().is_empty() {
        model.id.as_str()
    } else {
        model.name.trim()
    };
    entry.insert("name".into(), Value::String(display_name.to_owned()));
    entry.insert("capabilities".into(), Value::Object(caps));

    let mut limit = Map::new();
    if let Some(ctx) = model.context_length.filter(|&v| v > 0) {
        limit.insert("context".into(), json!(ctx));
    }
    if let Some(out) = model.max_output_tokens.filter(|&v| v > 0) {
        limit.insert("output".into(), json!(out));
    }
    if !limit.is_empty() {
        entry.insert("limit".into(), Value::Object(limit));
    }

    if let Some(cost) = &model.cost
        && cost.input.is_finite()
        && cost.output.is_finite()
        && cost.input >= 0.0
        && cost.output >= 0.0
    {
        let mut c = Map::new();
        c.insert("input".into(), json!(cost.input));
        c.insert("output".into(), json!(cost.output));
        let mut cache = Map::new();
        if let Some(r) = cost.cache_read.filter(|v| v.is_finite() && *v >= 0.0) {
            cache.insert("read".into(), json!(r));
        }
        if let Some(w) = cost.cache_write.filter(|v| v.is_finite() && *v >= 0.0) {
            cache.insert("write".into(), json!(w));
        }
        if !cache.is_empty() {
            c.insert("cache".into(), Value::Object(cache));
        }
        entry.insert("cost".into(), Value::Object(c));
    }

    Value::Object(entry)
}

fn pick_preferred_default(models: &[ModelEntry]) -> Option<String> {
    let chat: Vec<&ModelEntry> = models.iter().filter(|m| is_text_chat_model(m)).collect();
    for needle in [
        "claude-sonnet",
        "claude-opus",
        "gpt-6",
        "gpt-5",
        "deepseek-v4",
        "gemini",
    ] {
        if let Some(found) = chat.iter().find(|m| m.id.to_ascii_lowercase().contains(needle)) {
            return Some(found.id.clone());
        }
    }
    chat.first().map(|m| m.id.clone())
}

/// Merges `providers.modelseed` (OpenCode v2 canonical schema) into an existing `opencode.json` non-destructively.
pub fn merge_modelseed_provider(
    mut root: Map<String, Value>,
    api_key: &str,
    openai_base_url: &str,
    models: &[ModelEntry],
) -> Value {
    if !root.contains_key("$schema") {
        root.insert("$schema".into(), Value::String("https://opencode.ai/config.json".into()));
    }

    // Remove any stale legacy v1 `provider.modelseed` entry to prevent schema conflict diagnostics.
    if let Some(legacy) = root.get_mut("provider").and_then(Value::as_object_mut) {
        legacy.remove("modelseed");
    }

    let mut models_obj = Map::new();
    for m in models.iter().filter(|m| is_text_chat_model(m)) {
        models_obj.insert(m.id.clone(), model_entry_json(m));
    }

    let mut provider_def = Map::new();
    provider_def.insert("name".into(), Value::String("ModelSeed".into()));
    provider_def.insert(
        "package".into(),
        Value::String("@opencode/ai/providers/openai-compatible".into()),
    );
    provider_def.insert("env".into(), json!(["MODELSEED_API_KEY"]));
    provider_def.insert(
        "settings".into(),
        json!({
            "baseURL": openai_base_url,
            "apiKey": api_key,
        }),
    );
    provider_def.insert(
        "discovery".into(),
        json!({
            "format": "openrouter",
            "path": "/v1/models",
        }),
    );
    if !models_obj.is_empty() {
        provider_def.insert("models".into(), Value::Object(models_obj));
    }

    let providers = root
        .entry("providers")
        .or_insert_with(|| Value::Object(Map::new()));
    if !providers.is_object() {
        *providers = Value::Object(Map::new());
    }
    if let Some(map) = providers.as_object_mut() {
        map.insert("modelseed".into(), Value::Object(provider_def));
    }

    let has_model = root
        .get("model")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());
    if !has_model
        && let Some(default_id) = pick_preferred_default(models)
    {
        root.insert("model".into(), Value::String(format!("modelseed/{default_id}")));
    }

    Value::Object(root)
}

/// Removes ModelSeed API key from `opencode.json` on sign-out while preserving user config.
pub fn redact_modelseed_provider(mut root: Map<String, Value>) -> Value {
    if let Some(providers) = root.get_mut("providers").and_then(Value::as_object_mut) {
        providers.remove("modelseed");
    }
    if let Some(legacy) = root.get_mut("provider").and_then(Value::as_object_mut) {
        legacy.remove("modelseed");
    }
    if root
        .get("model")
        .and_then(Value::as_str)
        .is_some_and(|m| m.starts_with("modelseed/"))
    {
        root.remove("model");
    }
    Value::Object(root)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn sync_opencode_config(
    api_key: &str,
    openai_base_url: &str,
    models: &[ModelEntry],
) -> Result<(String, usize), String> {
    use std::fs;

    let path = opencode_config_path().ok_or_else(|| "config_path_unavailable".to_owned())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create config dir failed: {e}"))?;
    }
    let existing: Map<String, Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    let synced_count = models.iter().filter(|m| is_text_chat_model(m)).count();
    let merged = merge_modelseed_provider(existing, api_key, openai_base_url, models);
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(&merged).map_err(|e| format!("serialize failed: {e}"))?;
    fs::write(&tmp, bytes).map_err(|e| format!("write temp config failed: {e}"))?;
    #[cfg(windows)]
    fs::remove_file(&path).ok();
    fs::rename(&tmp, &path).map_err(|e| format!("rename config failed: {e}"))?;
    Ok((path.display().to_string(), synced_count))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn clear_opencode_config() {
    use std::fs;
    let Some(path) = opencode_config_path() else { return };
    let Ok(raw) = fs::read_to_string(&path) else { return };
    let Ok(Value::Object(existing)) = serde_json::from_str::<Value>(&raw) else { return };
    let cleaned = redact_modelseed_provider(existing);
    let tmp = path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(&cleaned)
        && fs::write(&tmp, bytes).is_ok()
    {
        #[cfg(windows)]
        fs::remove_file(&path).ok();
        fs::rename(&tmp, &path).ok();
    }
}

#[cfg(target_arch = "wasm32")]
pub fn sync_opencode_config(
    _api_key: &str,
    _openai_base_url: &str,
    _models: &[ModelEntry],
) -> Result<(String, usize), String> {
    Ok((String::new(), 0))
}

#[cfg(target_arch = "wasm32")]
pub fn clear_opencode_config() {}
