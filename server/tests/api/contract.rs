// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every response the tests see is checked against `api/openapi.yaml` (audit O1): its status
//! must be documented for the route, and a JSON body must match the documented schema.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

use axum::http::{Method, StatusCode};
use jsonschema::Validator;
use serde_json::Value;

static SPEC: LazyLock<Value> = LazyLock::new(|| {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../api/openapi.yaml");
    let yaml = std::fs::read_to_string(path).expect("api/openapi.yaml");
    serde_yaml_ng::from_str(&yaml).expect("the contract is valid YAML")
});

static VALIDATORS: LazyLock<Mutex<HashMap<String, Arc<Validator>>>> = LazyLock::new(Mutex::default);

/// The documented route for `uri`: literal segments win over `{placeholders}`.
fn route(uri: &str) -> Option<&'static str> {
    let path = uri.split('?').next().unwrap_or(uri);
    let parts: Vec<&str> = path.split('/').collect();
    SPEC["paths"]
        .as_object()?
        .keys()
        .filter_map(|template| {
            let tparts: Vec<&str> = template.split('/').collect();
            if tparts.len() != parts.len() {
                return None;
            }
            let mut literal = 0;
            for (t, p) in tparts.iter().zip(&parts) {
                if t.starts_with('{') && t.ends_with('}') {
                    continue;
                }
                // `/calendar/{token}.ics`: a placeholder with a suffix.
                if let Some((_, suffix)) = t.split_once('}')
                    && t.starts_with('{')
                    && p.ends_with(suffix)
                {
                    continue;
                }
                if t != p {
                    return None;
                }
                literal += 1;
            }
            Some((literal, template.as_str()))
        })
        .max_by_key(|(literal, _)| *literal)
        .map(|(_, template)| template)
}

/// JSON pointer escaping (RFC 6901), percent-encoded as a URI fragment needs.
fn escape(part: &str) -> String {
    part.replace('~', "~0")
        .replace('/', "~1")
        .replace('{', "%7B")
        .replace('}', "%7D")
}

fn resolve(value: &Value) -> &Value {
    match value["$ref"].as_str() {
        Some(pointer) => SPEC
            .pointer(pointer.trim_start_matches('#'))
            .unwrap_or_else(|| panic!("broken $ref {pointer}")),
        None => value,
    }
}

/// Panics when the response breaks the contract.
pub fn check(method: &Method, uri: &str, status: StatusCode, body: &Value) {
    let Some(template) = route(uri) else {
        // Only a deliberate request for an unknown route may miss the contract.
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{method} {uri} is not in api/openapi.yaml"
        );
        return;
    };
    let verb = method.as_str().to_lowercase();
    let operation = &SPEC["paths"][template][&verb];
    assert!(
        operation.is_object(),
        "{method} {template} is not in api/openapi.yaml"
    );
    let code = status.as_str();
    let response = resolve(&operation["responses"][code]);
    assert!(
        response.is_object(),
        "{method} {template} answered {status}, which api/openapi.yaml does not list: {body}"
    );
    if response["content"].get("application/json").is_none() || body.is_null() {
        // No JSON documented, or none sent (an empty body where one is documented fails the test itself).
        return;
    }
    let base = match operation["responses"][code]["$ref"].as_str() {
        Some(shared) => shared.to_owned(),
        None => format!("#/paths/{}/{verb}/responses/{code}", escape(template)),
    };
    let pointer = format!("{base}/content/application~1json/schema");
    let cached = VALIDATORS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&pointer)
        .cloned();
    let validator = cached.unwrap_or_else(|| {
        // The whole contract is the schema document; `$ref` picks this response's schema.
        let mut root = SPEC.clone();
        root["$ref"] = Value::String(pointer.clone());
        let built = Arc::new(
            jsonschema::draft202012::new(&root).unwrap_or_else(|e| panic!("schema {pointer}: {e}")),
        );
        VALIDATORS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(pointer.clone(), built.clone());
        built
    });
    let errors: Vec<String> = validator
        .iter_errors(body)
        .map(|e| format!("{} at {}", e, e.instance_path()))
        .collect();
    assert!(
        errors.is_empty(),
        "{method} {uri} ({status}) breaks api/openapi.yaml:\n  {}\nbody: {body}",
        errors.join("\n  ")
    );
}
