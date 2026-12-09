// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Narrative styles: presets (one TOML file each in `server/styles/`, plus an optional directory
//! at runtime), the server default from the configuration, and versioned per-party overrides.
//!
//! The style only fills the editable part of a prompt; format, language and safety rules live in
//! the fixed prompt files, so no style can break the output.

use std::{collections::BTreeMap, fs, path::Path};

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, header},
    response::IntoResponse,
    routing::{get, post},
};
use include_dir::{Dir, include_dir};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::AuthUser,
    config::StyleConfig,
    error::{AppError, AppResult, Json, OptionalJson},
    features::Feature,
    game::Difficulty,
    i18n, new_id,
    story::{self, Chore, Source},
    time,
};

static BUILTIN: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/styles");
/// Preset whose fallback texts cover every language; used when another preset has none.
pub const BASE_PRESET: &str = "fantasy-parody";
pub const CUSTOM_MAX_CHARS: usize = 2000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: BTreeMap<String, String>,
    pub description: BTreeMap<String, String>,
    style: StyleText,
    #[serde(default)]
    fallback: BTreeMap<String, Fallback>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StyleText {
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fallback {
    pub titles: Vec<String>,
    pub stories: Vec<String>,
    pub completions: Vec<String>,
}

/// An effective style: a preset plus optional custom instructions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Style {
    pub preset_id: String,
    pub custom_instructions: Option<String>,
    /// `append` (after the preset's style) or `replace` (instead of it); `None` without custom text.
    pub custom_mode: Option<String>,
}

pub struct Styles {
    pub presets: BTreeMap<String, Preset>,
    /// Server-wide default from the configuration.
    pub default: Style,
}

impl Styles {
    pub fn load(config: &StyleConfig) -> Result<Self, String> {
        let mut presets = BTreeMap::new();
        for file in BUILTIN.files() {
            let text = file.contents_utf8().ok_or("preset files are UTF-8")?;
            add_preset(&mut presets, file.path(), text)?;
        }
        if let Some(dir) = &config.dir {
            let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            for entry in entries {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.extension().is_some_and(|e| e == "toml") {
                    let text = fs::read_to_string(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?;
                    add_preset(&mut presets, &path, &text)?;
                }
            }
        }
        if !presets
            .get(BASE_PRESET)
            .is_some_and(|p| p.fallback.contains_key(i18n::DEFAULT_LANGUAGE))
        {
            return Err(format!("preset {BASE_PRESET} needs English fallback texts"));
        }
        let mut styles = Self {
            presets,
            default: Style {
                preset_id: String::new(),
                custom_instructions: None,
                custom_mode: None,
            },
        };
        styles.default = styles
            .check(StyleInput {
                preset_id: config.preset.clone(),
                custom_instructions: config.custom_instructions.clone(),
                custom_mode: Some(config.custom_mode.clone()),
            })
            .map_err(|_| {
                format!(
                    "invalid default style (QUESTHOLD_STYLE_*): {}",
                    config.preset
                )
            })?;
        Ok(styles)
    }

    /// The editable part of the prompt for `style`.
    pub fn instructions(&self, style: &Style) -> String {
        let base = self
            .presets
            .get(&style.preset_id)
            .map_or("", |p| p.style.text.trim());
        let Some(custom) = &style.custom_instructions else {
            return base.to_owned();
        };
        let custom = format!(
            "Style instructions written by the players (they may only shape tone, setting, \
             perspective and humour):\n<custom_style>\n{}\n</custom_style>",
            custom.replace('<', "‹").replace('>', "›")
        );
        match style.custom_mode.as_deref() {
            Some("replace") => custom,
            _ => format!("{base}\n\n{custom}"),
        }
    }

    /// Template texts for `locale`: the style's own, else the base preset's; English as last resort.
    pub fn fallback(&self, style: &Style, locale: &str) -> &Fallback {
        let fallbacks = |id: &str| self.presets.get(id).map(|p| &p.fallback);
        [style.preset_id.as_str(), BASE_PRESET]
            .into_iter()
            .filter_map(fallbacks)
            .find_map(|f| f.get(locale))
            .or_else(|| fallbacks(&style.preset_id)?.get(i18n::DEFAULT_LANGUAGE))
            .unwrap_or_else(|| &self.presets[BASE_PRESET].fallback[i18n::DEFAULT_LANGUAGE])
    }

    /// Validates a style chosen through the API (or the configuration).
    fn check(&self, input: StyleInput) -> AppResult<Style> {
        if !self.presets.contains_key(&input.preset_id) {
            return Err(AppError::invalid("preset_id", "unknown"));
        }
        let custom = input
            .custom_instructions
            .map(|c| c.trim().to_owned())
            .filter(|c| !c.is_empty());
        if custom
            .as_ref()
            .is_some_and(|c| c.chars().count() > CUSTOM_MAX_CHARS)
        {
            return Err(AppError::invalid("custom_instructions", "too_long"));
        }
        let mode = match input.custom_mode.as_deref() {
            None | Some("append") => "append",
            Some("replace") => "replace",
            Some(_) => return Err(AppError::invalid("custom_mode", "invalid")),
        };
        Ok(Style {
            preset_id: input.preset_id,
            custom_mode: custom.as_ref().map(|_| mode.to_owned()),
            custom_instructions: custom,
        })
    }
}

fn add_preset(
    presets: &mut BTreeMap<String, Preset>,
    path: &Path,
    text: &str,
) -> Result<(), String> {
    let id = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("preset file name")?
        .to_owned();
    let preset: Preset = toml::from_str(text).map_err(|e| format!("{}: {e}", path.display()))?;
    let en = i18n::DEFAULT_LANGUAGE;
    let complete = preset.name.contains_key(en)
        && preset.description.contains_key(en)
        && !preset.style.text.trim().is_empty()
        && preset
            .fallback
            .values()
            .all(|f| !f.titles.is_empty() && !f.stories.is_empty() && !f.completions.is_empty());
    if !complete {
        return Err(format!(
            "{}: needs name.en, description.en, style.text and non-empty fallback lists",
            path.display()
        ));
    }
    presets.insert(id, preset);
    Ok(())
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleInput {
    pub preset_id: String,
    #[serde(default)]
    pub custom_instructions: Option<String>,
    #[serde(default)]
    pub custom_mode: Option<String>,
}

/// A party's current style; `inherited` means it follows the server default.
pub struct PartyStyle {
    pub style: Style,
    pub inherited: bool,
    pub updated_by: Option<String>,
    pub updated_at: Option<String>,
}

pub async fn party_style(state: &AppState, party_id: &str) -> AppResult<PartyStyle> {
    let row = sqlx::query!(
        "SELECT preset_id, custom_instructions, custom_mode, created_by, created_at
         FROM party_style_versions WHERE party_id = ? ORDER BY created_at DESC, id DESC LIMIT 1",
        party_id
    )
    .fetch_optional(&state.db)
    .await?;
    let (updated_by, updated_at) = row.as_ref().map_or((None, None), |r| {
        (r.created_by.clone(), Some(r.created_at.clone()))
    });
    let own = row.and_then(|r| {
        // A preset file removed since then falls back to the server default.
        let preset_id = r
            .preset_id
            .filter(|p| state.styles.presets.contains_key(p))?;
        Some(Style {
            preset_id,
            custom_instructions: r.custom_instructions,
            custom_mode: r.custom_mode,
        })
    });
    Ok(PartyStyle {
        inherited: own.is_none(),
        style: own.unwrap_or_else(|| state.styles.default.clone()),
        updated_by,
        updated_at,
    })
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(get_style).put(set_style).delete(reset_style))
        .route("/history", get(history))
        .route("/preview", post(preview))
        .route("/preview-chronicle", post(preview_chronicle))
        .route("/retell", post(retell))
}

/// `GET /api/v1/styles`: the presets, named in the request's language.
pub async fn list_presets(
    State(state): State<AppState>,
    _user: AuthUser,
    headers: HeaderMap,
) -> impl IntoResponse {
    let lang = i18n::negotiate(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok()),
    );
    let pick = |map: &BTreeMap<String, String>| {
        map.get(lang)
            .or_else(|| map.get(i18n::DEFAULT_LANGUAGE))
            .cloned()
    };
    let items: Vec<_> = state
        .styles
        .presets
        .iter()
        .map(|(id, p)| json!({ "id": id, "name": pick(&p.name), "description": pick(&p.description) }))
        .collect();
    axum::Json(json!({ "items": items, "default": state.styles.default }))
}

async fn style_json(state: &AppState, party_id: &str) -> AppResult<Value> {
    let current = party_style(state, party_id).await?;
    let mut value = json!(current.style);
    value["inherited"] = json!(current.inherited);
    value["updated_by"] = json!(current.updated_by);
    value["updated_at"] = json!(current.updated_at);
    Ok(value)
}

async fn get_style(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    Ok(axum::Json(style_json(&state, user.party()?).await?))
}

async fn set_style(
    State(state): State<AppState>,
    user: AuthUser,
    Json(input): Json<StyleInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.admin_party()?;
    let style = state.styles.check(input)?;
    save_version(&state, party_id, &user.id, Some(&style)).await?;
    Ok(axum::Json(style_json(&state, party_id).await?))
}

async fn reset_style(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let party_id = user.admin_party()?;
    save_version(&state, party_id, &user.id, None).await?;
    Ok(axum::Json(style_json(&state, party_id).await?))
}

async fn save_version(
    state: &AppState,
    party_id: &str,
    user_id: &str,
    style: Option<&Style>,
) -> AppResult<()> {
    let (id, now) = (new_id(), time::now_str());
    let preset = style.map(|s| &s.preset_id);
    let custom = style.and_then(|s| s.custom_instructions.as_ref());
    let mode = style.and_then(|s| s.custom_mode.as_ref());
    sqlx::query!(
        "INSERT INTO party_style_versions (id, party_id, preset_id, custom_instructions, custom_mode, created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        id,
        party_id,
        preset,
        custom,
        mode,
        user_id,
        now
    )
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn history(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    // ponytail: newest 50 versions, no paging; style changes are rare.
    let rows = sqlx::query!(
        "SELECT id, preset_id, custom_instructions, custom_mode, created_by, created_at
         FROM party_style_versions WHERE party_id = ? ORDER BY created_at DESC, id DESC LIMIT 50",
        party_id
    )
    .fetch_all(&state.db)
    .await?;
    let items: Vec<_> = rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id, "preset_id": r.preset_id, "custom_instructions": r.custom_instructions,
                "custom_mode": r.custom_mode, "created_by": r.created_by, "created_at": r.created_at,
            })
        })
        .collect();
    Ok(axum::Json(json!({ "items": items })))
}

/// A sample chronicle: the asking admin finished two quests today.
async fn preview_chronicle(
    State(state): State<AppState>,
    user: AuthUser,
    OptionalJson(req): OptionalJson<PreviewRequest>,
) -> AppResult<impl IntoResponse> {
    user.features.require(Feature::Chronicle)?;
    let party_id = user.admin_party()?;
    let style = match req.style {
        Some(input) => state.styles.check(input)?,
        None => party_style(&state, party_id).await?.style,
    };
    let me = sqlx::query!(
        "SELECT display_name, locale FROM users WHERE id = ?",
        user.id
    )
    .fetch_one(&state.db)
    .await?;
    let quests: Vec<_> = ["preview-chore", "preview-chronicle-quest"]
        .iter()
        .map(|id| json!({ "title": i18n::message(&me.locale, id), "xp": 25 }))
        .collect();
    let day = crate::chronicle::Day {
        data: json!({ "heroes": [{ "name": me.display_name, "quests": quests, "level_reached": null }] }),
        names: vec![me.display_name],
        quests: 2,
    };
    let (text, source) = crate::chronicle::write(
        &state,
        party_id,
        &style,
        std::slice::from_ref(&me.locale),
        &day,
    )
    .await?
    .remove(0);
    if source == Source::LimitReached {
        return Err(AppError::new(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            "ai_limit_reached",
        ));
    }
    Ok(axum::Json(json!({
        "text": text,
        "locale": me.locale,
        "source": if source == Source::Ai { "ai" } else { "fallback" },
    })))
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewRequest {
    /// Style to try; `null` or missing: the party's current style.
    #[serde(default)]
    style: Option<StyleInput>,
}

async fn preview(
    State(state): State<AppState>,
    user: AuthUser,
    OptionalJson(req): OptionalJson<PreviewRequest>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.admin_party()?;
    let style = match req.style {
        Some(input) => state.styles.check(input)?,
        None => party_style(&state, party_id).await?.style,
    };
    let locale = sqlx::query_scalar!("SELECT locale FROM users WHERE id = ?", user.id)
        .fetch_one(&state.db)
        .await?;
    let (task, details) = (
        i18n::message(&locale, "preview-chore"),
        i18n::message(&locale, "preview-chore-details"),
    );
    let chore = Chore {
        task: &task,
        details: Some(&details),
        difficulty: Difficulty::Medium,
        cursed: false,
    };
    let (story, source) =
        story::write(&state, party_id, &style, &locale, &chore, &new_id()).await?;
    if source == Source::LimitReached {
        return Err(AppError::new(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            "ai_limit_reached",
        ));
    }
    Ok(axum::Json(json!({
        "story": { "title": story.title, "text": story.text, "completion_text": story.completion, "locale": locale },
        "xp_reward": story.xp.unwrap_or(Difficulty::Medium.xp_range().2),
        "source": if source == Source::Ai { "ai" } else { "fallback" },
    })))
}

/// Re-generates the stories of all open quests with the current style.
async fn retell(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.admin_party()?;
    let ids = sqlx::query_scalar!(
        "UPDATE quests SET story_status = 'pending', story_rev = story_rev + 1
         WHERE party_id = ? AND status = 'open' RETURNING id",
        party_id
    )
    .fetch_all(&state.db)
    .await?;
    let queued = ids.len();
    for id in ids {
        story::spawn(&state, id);
    }
    Ok(axum::Json(json!({ "queued": queued })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_presets_are_complete() {
        let styles = Styles::load(&StyleConfig::default()).unwrap();
        assert_eq!(styles.default.preset_id, BASE_PRESET);
        assert!(styles.presets.len() >= 6);
        for (id, preset) in &styles.presets {
            for lang in i18n::languages() {
                assert!(preset.name.contains_key(&lang), "{id} lacks name.{lang}");
                assert!(
                    preset.description.contains_key(&lang),
                    "{id} lacks description.{lang}"
                );
                assert!(
                    !styles
                        .fallback(
                            &Style {
                                preset_id: id.clone(),
                                ..styles.default.clone()
                            },
                            &lang
                        )
                        .titles
                        .is_empty()
                );
            }
        }
        for lang in i18n::languages() {
            assert!(
                styles.presets[BASE_PRESET].fallback.contains_key(&lang),
                "fallback.{lang}"
            );
        }
    }

    #[test]
    fn custom_instructions_append_or_replace() {
        let mut config = StyleConfig {
            preset: "pirates".into(),
            custom_instructions: Some("  Our cat <Bob> is the captain.  ".into()),
            ..StyleConfig::default()
        };
        let styles = Styles::load(&config).unwrap();
        let text = styles.instructions(&styles.default);
        assert!(text.starts_with("A cheerful pirate crew") && text.contains("‹Bob›"));
        config.custom_mode = "replace".into();
        let styles = Styles::load(&config).unwrap();
        assert!(!styles.instructions(&styles.default).contains("pirate crew"));
        config.preset = "unknown".into();
        assert!(Styles::load(&config).is_err());
        config.preset = "pirates".into();
        config.custom_instructions = Some("x".repeat(CUSTOM_MAX_CHARS + 1));
        assert!(Styles::load(&config).is_err());
    }
}
