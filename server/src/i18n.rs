// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Server-side translations with Fluent. Every directory in `server/locales/` is one language;
//! adding a language needs no code change (see docs/translating.md).

use std::{collections::BTreeMap, sync::LazyLock};

use fluent_bundle::{FluentArgs, FluentResource, FluentValue, concurrent::FluentBundle};
use include_dir::{Dir, include_dir};
use unic_langid::LanguageIdentifier;

pub const DEFAULT_LANGUAGE: &str = "en";

static LOCALES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/locales");

static BUNDLES: LazyLock<BTreeMap<String, FluentBundle<FluentResource>>> = LazyLock::new(|| {
    let mut bundles = BTreeMap::new();
    for dir in LOCALES.dirs() {
        let lang = dir.path().to_string_lossy().into_owned();
        let id: LanguageIdentifier = lang
            .parse()
            .expect("locale directory must be a language tag");
        let mut bundle = FluentBundle::new_concurrent(vec![id]);
        bundle.set_use_isolating(false);
        for file in dir
            .files()
            .filter(|f| f.path().extension().is_some_and(|e| e == "ftl"))
        {
            let source = file
                .contents_utf8()
                .expect("ftl files are UTF-8")
                .to_owned();
            let resource = FluentResource::try_new(source).expect("valid Fluent syntax");
            bundle
                .add_resource(resource)
                .expect("no duplicate message ids");
        }
        bundles.insert(lang, bundle);
    }
    bundles
});

/// Supported language tags, e.g. ["de", "en"].
pub fn languages() -> Vec<String> {
    BUNDLES.keys().cloned().collect()
}

pub fn is_supported(lang: &str) -> bool {
    BUNDLES.contains_key(lang)
}

/// Picks the best supported language from an Accept-Language header (q-values respected).
pub fn negotiate(accept_language: Option<&str>) -> &'static str {
    let mut candidates: Vec<(f32, &str)> = accept_language
        .unwrap_or_default()
        .split(',')
        .filter_map(|part| {
            let mut pieces = part.trim().split(';');
            let tag = pieces.next()?.trim();
            let q = pieces
                .find_map(|p| p.trim().strip_prefix("q="))
                .and_then(|q| q.parse().ok())
                .unwrap_or(1.0);
            Some((q, tag))
        })
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    candidates
        .into_iter()
        .filter_map(|(_, tag)| {
            let primary = tag.split('-').next()?.to_ascii_lowercase();
            BUNDLES
                .get_key_value(primary.as_str())
                .map(|(k, _)| k.as_str())
        })
        .next()
        .unwrap_or(DEFAULT_LANGUAGE)
}

/// Translated message, falling back to English and then to the id itself.
pub fn message(lang: &str, id: &str) -> String {
    message_with(lang, id, &[])
}

/// Like [`message`], with Fluent variables (`$name`).
pub fn message_with(lang: &str, id: &str, args: &[(&str, FluentValue<'_>)]) -> String {
    let args: FluentArgs = args.iter().cloned().collect();
    [lang, DEFAULT_LANGUAGE]
        .iter()
        .filter_map(|l| BUNDLES.get(*l))
        .find_map(|bundle| {
            let pattern = bundle.get_message(id)?.value()?;
            let mut errors = vec![];
            Some(
                bundle
                    .format_pattern(pattern, Some(&args), &mut errors)
                    .into_owned(),
            )
        })
        .unwrap_or_else(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiation() {
        assert_eq!(negotiate(Some("de-DE,de;q=0.9,en;q=0.8")), "de");
        assert_eq!(negotiate(Some("fr-FR, en;q=0.5, de;q=0.7")), "de");
        assert_eq!(negotiate(Some("fr")), "en");
        assert_eq!(negotiate(None), "en");
    }

    #[test]
    fn every_language_has_every_message() {
        let en = &BUNDLES["en"];
        let ids: Vec<&str> = LOCALES
            .get_dir("en")
            .unwrap()
            .files()
            .flat_map(|f| f.contents_utf8().unwrap().lines())
            .filter_map(|l| l.split_once(" = ").map(|(id, _)| id))
            .collect();
        assert!(!ids.is_empty());
        for (lang, bundle) in BUNDLES.iter() {
            for id in &ids {
                assert!(en.has_message(id));
                assert!(bundle.has_message(id), "{lang} lacks {id}");
            }
        }
        assert_eq!(message("de", "not_found"), "Nicht gefunden.");
        assert_eq!(message("xx", "not_found"), "Not found.");
    }
}
