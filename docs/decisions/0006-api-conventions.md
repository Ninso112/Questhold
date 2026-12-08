# 0006: API conventions

Status: Accepted

## Context

Server and Android client are developed together but released independently; the API must be
predictable and stable.

## Decision

- Base path `/api/v1`. Breaking changes need `/api/v2`; additive changes (new fields, endpoints)
  are allowed in v1 and clients ignore unknown fields.
- JSON with `snake_case` fields. IDs are UUIDv7 strings. Instants are RFC 3339 UTC strings,
  local dates `YYYY-MM-DD`, local times `HH:MM`.
- Collections use cursor pagination: `?limit=` (default 50, max 200) and `?cursor=`; responses
  are `{ "items": [...], "next_cursor": "…" | null }`.
- Errors always use one shape:
  `{ "error": { "code": "quest_already_completed", "message": "…", "details": { … } } }`.
  `code` is stable and doubles as translation key; `message` is localized from `Accept-Language`
  (falls back to the user's locale, then English). Validation errors list fields in `details`.
- Partial updates use `PATCH` with only the changed fields; `null` clears an optional field.
- `GET /api/v1/meta` is public and reports API version, minimum supported app version,
  registration mode and the difficulty/XP table.
- User-facing text that the server creates (stories, feed, push) is either generated in the
  reader's language or sent as structured data the client renders.

## Consequences

- One error type in the server maps domain errors to HTTP status and code.
- The client can show localized messages from `code` even if `message` is missing.
