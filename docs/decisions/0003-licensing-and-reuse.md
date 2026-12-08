# 0003: GPL-3.0-or-later and REUSE

Status: Accepted

## Context

Questhold is free software and should stay free, including forks and self-hosted variants.

## Decision

- License: GPL-3.0-or-later.
- The repository follows the [REUSE specification](https://reuse.software/): source files carry
  SPDX headers, other files are covered by `REUSE.toml`. CI runs `reuse lint`.
- Dependencies must use GPL-compatible licenses. For Rust this is enforced with `cargo deny`
  (`server/deny.toml`); Android dependencies are reviewed when added.

## Consequences

- New file types need either an SPDX header or an entry in `REUSE.toml`.
- Some dependencies (e.g. GPL-incompatible licenses) cannot be used.
