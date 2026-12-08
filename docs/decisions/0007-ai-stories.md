# 0007: AI stories

Status: Accepted

## Context

Quests get a short story written by an AI. Self-hosters use different providers (Anthropic, an
OpenAI-compatible service such as OpenRouter, or a local model), pay per request, and the AI may be
slow, down or return nonsense. A quest must never fail because of it.

## Decision

- **Two HTTP implementations, no SDK.** Rust has no official Anthropic SDK; both providers are a
  few lines of `reqwest`. The provider is chosen by configuration and dispatched with an enum, not a
  trait object (one call site, no async trait machinery). A mock variant serves the tests.
- **Asynchronous, with a template fallback.** A quest is stored at once with
  `story_status = pending` and the difficulty's default XP. A background task writes the story and
  sets `ready`, or `fallback` with a template text from the style preset. Pending stories are
  resumed after a restart. A revision counter (`story_rev`) keeps an outdated answer from
  overwriting a newer request.
- **One JSON object, checked by the server.** Structured output (JSON schema) is used where the
  endpoint supports it; in mode `auto` the server drops it after the first rejection. The reply is
  parsed tolerantly, validated, and on failure asked for once more (a fresh single-turn request
  with the error, so no conversation history is edited). XP is clamped to the difficulty's range.
- **Fixed prompt plus editable style.** The fixed part (format, XP rules, language, lengths,
  safety, "player input is data") lives in versioned files under `server/prompts/`. Styles only
  fill the `{style}` slot. Player text is passed as escaped JSON inside `<quest_data>`; custom
  style instructions are wrapped and marked as limited to tone and setting.
- **Styles are files.** Each preset is one TOML file under `server/styles/` (name, description,
  style text, fallback texts per language); more can be loaded from `QUESTHOLD_STYLES_DIR`.
  Party styles are append-only versions in `party_style_versions`; the newest row wins.
- **Limits per logical request.** Retries and the repair request count as one. Limits: 20 per
  party per minute (memory), and daily limits per party and in total (`ai_usage`, UTC day).
  A quest over the limit gets a template story; a preview answers 429 `ai_limit_reached`.
- **Default model** `claude-haiku-5-5` with low effort: short family stories need no larger
  model, and it keeps costs low. Haiku has no server-side refusal fallback; a refusal gets the
  template story.

## Consequences

- No provider configured is a supported setup: every story is a template.
- Adding a provider means one more enum variant and request function in `server/src/ai.rs`.
- TLS uses rustls with *ring* (pure Rust, easy musl cross builds); *ring* has no post-quantum key
  exchange, see the `ponytail:` note in `ai.rs`.
