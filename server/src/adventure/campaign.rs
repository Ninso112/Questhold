// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The campaign: chapters unlocked by party XP, written by the AI.

use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState, activity,
    ai::Prompt,
    error::AppResult,
    game, i18n,
    play::{party_locales, texts_for},
    story, time,
};

use super::*;

fn template_chapter(locales: &[String], chapter: i64) -> Value {
    let n = (chapter - 1) % TEMPLATE_CHAPTERS + 1;
    let texts: serde_json::Map<String, Value> = locales
        .iter()
        .map(|locale| {
            let title = i18n::message(locale, &format!("chapter-{n}-title"));
            let text = i18n::message(locale, &format!("chapter-{n}-text"));
            (locale.clone(), json!({ "title": title, "text": text }))
        })
        .collect();
    Value::Object(texts)
}

/// The unfinished chapter, created when there is none: (chapter, goal, progress).
pub(super) async fn current_chapter(
    db: &mut SqliteConnection,
    party_id: &str,
    ai: bool,
) -> AppResult<(i64, i64, i64)> {
    if let Some(c) = sqlx::query!(
        "SELECT chapter, goal, progress FROM campaign_chapters
         WHERE party_id = ? AND completed_at IS NULL ORDER BY chapter DESC LIMIT 1",
        party_id
    )
    .fetch_optional(&mut *db)
    .await?
    {
        return Ok((c.chapter, c.goal, c.progress));
    }
    let chapter = sqlx::query_scalar!(
        r#"SELECT COALESCE(MAX(chapter), 0) + 1 AS "n!: i64" FROM campaign_chapters WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(&mut *db)
    .await?;
    let goal = game::CHAPTER_XP_PER_MEMBER * crate::party::member_count(db, party_id).await?.max(1);
    let texts = template_chapter(&party_locales(db, party_id).await?, chapter).to_string();
    let status = if ai { "pending" } else { "ready" };
    sqlx::query!(
        "INSERT INTO campaign_chapters (party_id, chapter, goal, texts, status) VALUES (?, ?, ?, ?, ?)",
        party_id,
        chapter,
        goal,
        texts,
        status
    )
    .execute(&mut *db)
    .await?;
    Ok((chapter, goal, 0))
}

pub(super) async fn advance_campaign(
    tx: &mut SqliteConnection,
    party_id: &str,
    mut xp: i64,
    ai: bool,
) -> AppResult<Vec<i64>> {
    let mut written = vec![];
    loop {
        let (chapter, goal, progress) = current_chapter(tx, party_id, ai).await?;
        if progress + xp < goal {
            let progress = progress + xp;
            sqlx::query!(
                "UPDATE campaign_chapters SET progress = ? WHERE party_id = ? AND chapter = ?",
                progress,
                party_id,
                chapter
            )
            .execute(&mut *tx)
            .await?;
            return Ok(written);
        }
        xp -= goal - progress;
        let now = time::now_str();
        sqlx::query!(
            "UPDATE campaign_chapters SET progress = goal, completed_at = ? WHERE party_id = ? AND chapter = ?",
            now,
            party_id,
            chapter
        )
        .execute(&mut *tx)
        .await?;
        pay_all(tx, party_id, game::CHAPTER_REWARD).await?;
        let data = json!({ "chapter": chapter, "reward": game::CHAPTER_REWARD });
        activity::add(tx, party_id, None, "chapter_completed", None, data).await?;
        if ai {
            written.push(chapter + 1);
        }
    }
}

/// Writes a chapter's texts with the AI in the background (once per chapter at a time).
pub fn spawn_chapter(state: &AppState, party_id: &str, chapter: i64) {
    let key = format!("chapter:{party_id}:{chapter}");
    if !state.start(&key) {
        return;
    }
    let (state, party_id) = (state.clone(), party_id.to_owned());
    tokio::spawn(async move {
        if let Err(e) = write_chapter(&state, &party_id, chapter).await {
            tracing::error!(party_id, error = ?e, "writing the chapter failed");
        }
        state.done(&key);
    });
}

async fn write_chapter(state: &AppState, party_id: &str, chapter: i64) -> AppResult<()> {
    let mut conn = state.db.acquire().await?;
    let earlier = sqlx::query!(
        "SELECT texts FROM campaign_chapters WHERE party_id = ? AND chapter < ? ORDER BY chapter",
        party_id,
        chapter
    )
    .fetch_all(&mut *conn)
    .await?;
    let heroes = sqlx::query_scalar!(
        "SELECT display_name FROM users WHERE party_id = ?",
        party_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let chores = sqlx::query_scalar!(
        "SELECT q.title FROM quest_completions c JOIN quests q ON q.id = c.quest_id
         WHERE q.party_id = ? ORDER BY c.completed_at DESC LIMIT 8",
        party_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let stored = sqlx::query_scalar!(
        "SELECT texts FROM campaign_chapters WHERE party_id = ? AND chapter = ?",
        party_id,
        chapter
    )
    .fetch_one(&mut *conn)
    .await?;
    let mut texts: Value = serde_json::from_str(&stored).unwrap_or_default();
    let style = crate::style::party_style(state, party_id).await?.style;
    let locales = party_locales(&mut conn, party_id).await?;
    if !locales.is_empty() && story::reserve(state, party_id).await? {
        // All languages tell the same story, so the first one's earlier chapters are the context.
        let earlier: Vec<Value> = earlier
            .iter()
            .map(|e| {
                texts_for(
                    &serde_json::from_str(&e.texts).unwrap_or_default(),
                    &locales[0],
                )
            })
            .collect();
        let data = json!({
            "chapter": chapter,
            "earlier_titles": earlier.iter().map(|e| e["title"].clone()).collect::<Vec<_>>(),
            "last_chapter": earlier.last().map(|e| e["text"].clone()),
            "heroes": heroes,
            "recent_chores": chores,
        });
        let prompt = Prompt {
            system: PROMPT
                .replace("{language}", &story::languages(&locales))
                .replace("{style}", &state.styles.instructions(&style)),
            user: format!(
                "Write chapter {chapter}.\n\n<campaign_data>\n{}\n</campaign_data>",
                story::as_data(&data)
            ),
            schema: json!({
                "type": "object",
                "properties": { "title": { "type": "string" }, "text": { "type": "string" } },
                "required": ["title", "text"],
                "additionalProperties": false,
            }),
        };
        match story::generate_all(state, prompt, &locales, validate_chapter).await {
            Ok(all) => all.into_iter().for_each(|(locale, t)| texts[locale] = t),
            Err(e) => tracing::warn!(error = %e, "chapter generation failed; keeping the template"),
        }
    }
    let texts = texts.to_string();
    sqlx::query!(
        "UPDATE campaign_chapters SET texts = ?, status = 'ready' WHERE party_id = ? AND chapter = ?",
        texts,
        party_id,
        chapter
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub(super) fn validate_chapter(v: &Value) -> Result<Value, String> {
    let field = |key: &str, max: usize| -> Result<String, String> {
        let text = v[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("`{key}` must be a non-empty string"))?;
        if text.chars().count() > max {
            return Err(format!("`{key}` is longer than {max} characters"));
        }
        Ok(text.to_owned())
    };
    let title = field("title", 80)?;
    if title.contains('\n') {
        return Err("`title` must be a single line".into());
    }
    Ok(json!({ "title": title, "text": field("text", 900)? }))
}
