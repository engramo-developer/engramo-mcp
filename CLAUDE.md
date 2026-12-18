# engramo-mcp — Claude Code Guide

## Project Overview

Standalone Rust 2024 binary that exposes the EngrAmo flashcard API to AI clients. Two transports, one binary:
- `engramo-mcp stdio` (default) — Claude Desktop, Cursor. One process = one user (`ENGRAMO_API_TOKEN` env var).
- `engramo-mcp http` — Streamable HTTP at `/` (root) for remote clients (e.g. ChatGPT). Multi-user: each session
  authenticates with its own `Authorization: Bearer <token>`; there is no global token in this mode.

**Stack:** Rust 2024 · rmcp 3 · reqwest 0.13 · Tokio · Tracing

---

## Architecture

```
src/
├── main.rs          — CLI (Stdio/Http subcommands); http mode wires an axum Router (auth
│                       middleware + task-local bearer token + request body limit) around rmcp's
│                       StreamableHttpService, plus an unauthenticated `GET /version` route
├── version.rs       — server_version() (compile-time Cargo name/version) + the `GET /version`
│                       handler; reused by the always-on `get_server_version` MCP tool
├── lib.rs           — re-exports public modules
├── config.rs        — McpConfig: ENGRAMO_API_URL (required), ENGRAMO_API_TOKEN (optional — required
│                       only for stdio, see require_token()), ENGRAMO_ENABLE_PAID_AI (default off)
├── client.rs        — EngramoClient: typed HTTP client, attaches X-Api-Key header; every request waits
│                       for one of MAX_CONCURRENT_UPSTREAM (4) slots — per process in stdio, per token
│                       in http (UpstreamLimits) — since engram-api's DB pool is tiny
├── error.rs         — ApiError enum: maps HTTP status → typed error
│                       (402/429 → QuotaExceeded, 403 `FEATURE_NOT_ENTITLED` → FeatureNotEntitled; both
│                       messages end with PLAN_CHANGE_HINT — plans aren't self-service, never point at an app screen)
├── http_auth.rs     — http mode's auth edge: bearer extraction/validation, the CURRENT_BEARER_TOKEN
│                       task-local, and SessionTokens (binds each MCP session to the token that
│                       opened it — rmcp authorizes later requests on the session id alone)
├── dto.rs           — lightweight DTOs mirroring API JSON shapes
├── catalog_filters.rs — pure helpers for catalog front/back languages, topics, levels (normalize, join/split
│                       `learn`, level groups, filter hint) + `filter_options_view` shared by the
│                       `get_catalog_filter_options` tool and `engramo://catalog-filters`
├── subscription.rs  — the caller's userId/plan/limits/usage as one normalized view (shared by the
│                       `get_subscription_usage` tool and `engramo://subscription`), plus the resource /
│                       feature labels and UTC reset rules `error.rs` uses for quota / plan-feature messages
├── server.rs        — EngramoMcpServer: ServerHandler impl + always-on tool handlers; `new()`
│                       conditionally sums in `Self::paid_ai_tools_router()` when the flag is on;
│                       `with_tts()` separately sums in the local-TTS router (see `tts/` below)
├── tools/
│   ├── mod.rs
│   ├── catalogs.rs  — ListCatalogsParams, GetCatalogParams, SetCatalogShadowingParams, ShareCatalogParams, UnshareCatalogParams, ListCatalogSharesParams, … + ok_json/err_result helpers
│   ├── cards.rs     — ListCardsParams, GetCardParams, UpdateCardParams, DeleteCardParams
│   ├── learning.rs  — DueCardsParams, AddCardToLearningParams, AddCatalogToLearningParams
│   ├── learning_paths.rs — ListLearningPathsParams, GetLearningPathParams, …
│   ├── search.rs    — SearchParams
│   ├── media.rs     — ListMediaParams
│   ├── generate.rs  — GenerateCardParams, GenerateCatalogWithCardsParams, GenerateCardsParams
│   │                   (bring-your-own-AI — always on, no server-side generation cost)
│   ├── ai.rs        — feature-flagged paid-AI tools (TTS, translate, dictionary, AI-agent chat,
│   │                   translate_batch_import) — own `#[tool_router(router = paid_ai_tools_router)]`
│   │                   impl block on `EngramoMcpServer`, only registered when ENGRAMO_ENABLE_PAID_AI is on
│   ├── quizzes.rs   — `preview_quizzes` + `check_quizzes` (read-only; own `quiz_tools_router`) and the `quizTells` helpers the write tools use (see `quiz_preview/`)
│   ├── youtube.rs   — `parse_youtube_captions` (pure/offline) + `generate_youtube_catalog` (thin wrapper that
│   │                   builds a `generate_catalog_with_cards` request of clip cards), both always on in stdio + http: params,
│   │                   own `#[tool_router(router = youtube_tools_router)]` impl block; never fetches YouTube
│   └── tts.rs       — local, bring-your-own-key TTS tools (list_tts_voices, generate_card_audio);
│                       own `#[tool_router(router = local_tts_tools_router)]` impl block, only
│                       registered by `EngramoMcpServer::with_tts()` — stdio only, see `tts/` below
├── tts/             — engine-agnostic local TTS layer, **stdio-only** (see the Transport invariant
│                       below); never wired into `http` mode
│   ├── mod.rs       — TtsEngine trait, TtsConfig::from_env()/from_lookup(), env var names/defaults
│   ├── gemini.rs    — GeminiTts: key rotation across ENGRAMO_TTS_GEMINI_API_KEYS, voice catalog,
│   │                   per-key error classification, upstream-text scrubbing
│   └── mp3.rs       — AudioEncoder seam + pcm16_mono_to_mp3 (statically linked LAME, LGPL-2.0 —
│                       see THIRD_PARTY_LICENSES)
├── youtube/         — pure helpers for `parse_youtube_captions`: `mod.rs` (video id from URL/bare id, time
│   │                   strings), `segmenter.rs` (faithful port of the web app's youtube-segmenter.ts; no regex crate)
│   └── segmenter_tests.rs — port of the web spec + fixtures
├── resources/
│   └── mod.rs       — MCP Resources: engramo://catalogs, due, stats, learning-paths, subscription, card-schema, catalog-filters
└── prompts/
    └── mod.rs       — MCP Prompts: review_session, create_flashcard, create_language_deck, create_youtube_deck, explain_card, study_plan, add_quizzes, review_quizzes
```

---

## MCP-Specific Conventions

### Tool Error Handling
- **Never** propagate `Err()` from a tool handler — this crashes the MCP client's tool-calling loop.
- All errors must be returned as `Ok(CallToolResult { is_error: true, content: [error_text] })`.
- Use `err_result(e)` (from `tools::catalogs`) to build the error result.
- Use `parse_uuid(s)` to parse UUID strings — returns `Result<Uuid, String>` for use with `err_result`.

### Rich-Text Span Validation (R1–R5)
Spans must satisfy all five rules or `rich_text` is discarded:
- **R1**: `text` is set to the full plain sentence (validation anchor)
- **R2**: Every `span.text` is a verbatim substring of `text`
- **R3**: Spans cover ALL of `text` — no gaps, no extra characters
- **R4**: Concatenation of all `span.text` values equals `text` exactly
- **R5**: If no styling is needed, omit `rich_text` entirely

`normalize_card_content` in `server.rs` enforces these rules and strips LLM-injected marker characters.

### HTTP Client
- All requests include `X-Api-Key: <token>` header.
- `EngramoClient` methods return `Result<T, ApiError>` — callers convert errors to `err_result`.
- Config loaded from env vars:
  - `ENGRAMO_API_URL` — base URL, e.g. `http://localhost:8080`
  - `ENGRAMO_API_TOKEN` — user's API token (required for `stdio`; unused in `http` mode)
  - `ENGRAMO_ENABLE_PAID_AI` — `true`/`1`/`yes`/`on` to register the paid-AI tools (default off)
  - `MCP_PUBLIC_URL` — this server's public URL; **required in `http` mode** (startup fails without it), used
    for the OAuth metadata `resource` and the `WWW-Authenticate: Bearer resource_metadata="<url>/.well-known/oauth-protected-resource"` header on 401s. Unused by stdio.
  - `OPENAI_APPS_CHALLENGE` — optional OpenAI domain-verification token served (text/plain) at the
    unauthenticated `GET /.well-known/openai-apps-challenge`; unset/blank → 404. `http` only.
  - `MCP_BIND_ADDR` — bind address for `http` mode (default `0.0.0.0:8080`)
  - `ENGRAMO_TTS_GEMINI_API_KEYS` — one key or comma-separated list; **stdio only** (see `tts/mod.rs`,
    read only by `run_stdio`). Unset/blank → both local-TTS tools absent. The generic `GEMINI_API_KEY`
    is deliberately never read.
  - `ENGRAMO_TTS_PROVIDER` — engine selector, default `gemini` (only value accepted today)
  - `ENGRAMO_TTS_MODEL` — Gemini TTS model id, default `gemini-3.8-flash-tts`
  - `ENGRAMO_TTS_VOICE` — default voice for `generate_card_audio`, default `Puck`

### Transport
- **stdio** (default): `cargo run -- stdio` (or no subcommand). One process = one user, `EngramoClient` built
  once from `ENGRAMO_API_TOKEN`. Compatible with Claude Desktop and Cursor.
  Start with: `ENGRAMO_API_URL=... ENGRAMO_API_TOKEN=... cargo run`
- **http**: `cargo run -- http`. Serves rmcp's `StreamableHttpService` at `/` (root, via `fallback_service` —
  axum no longer allows `nest_service` at root) behind an axum `Router`.
  A `bearer_auth_middleware` (`http_auth.rs`) extracts `Authorization: Bearer <token>` and scopes it into a
  `tokio::task_local!` (`CURRENT_BEARER_TOKEN`) — the only way to reach the rmcp session factory, since
  `StreamableHttpService::new` takes a plain `Fn() -> Result<S, io::Error>` with no access to request
  headers. The factory runs synchronously inside `handle_post` while establishing a new session
  (`initialize` request), which is still within the task the middleware scoped, so `try_with` sees the
  value. Missing/empty bearer → `401` with `WWW-Authenticate: Bearer resource_metadata="…"` at the
  middleware, before a session is ever created. One
  `EngramoClient` (and thus one EngrAmo account) per MCP session, for the session's lifetime.
- **Session-open token check:** a POST without `Mcp-Session-Id` is validated before rmcp sees it: a bearer not
  starting with `engramo_` (current) or `engram_` (legacy) → 401 `invalid_token` (no upstream call); otherwise `GET /me` via the shared
  `HardenedClient` — upstream 401 → 401 `WWW-Authenticate: Bearer error="invalid_token", resource_metadata="…"`,
  403 counts as valid, network/timeout/5xx → 503 (no `WWW-Authenticate`). The probe has a 5 s timeout, and a token the API rejected is remembered (keyed hash) for 60 s so repeats skip the probe; valid tokens are not cached. A POST without a session id whose body is not a JSON-RPC `initialize` request → 400 (checked on the body, buffered up to 16 MiB, because rmcp decides statelessness from the body `_meta`, not the header; a stateless request would bypass session binding); requests carrying a session id
  and GET/DELETE are never probed.
- **Session binding (security):** rmcp authorizes every post-`initialize` request on the `Mcp-Session-Id`
  header alone, so `SessionTokens` records which token opened each session and 404s ("Session not found", no `WWW-Authenticate`) a request that presents a
  different one — otherwise a leaked session id would let anyone act as that session's owner. Sessions idle out
  after `SESSION_KEEP_ALIVE` (30 min); a token at its 32-session cap evicts and closes its least-recently-used
  session rather than getting a 429 (some clients open one session per parallel tool call). Requests are
  capped at 16 MiB (`RequestBodyLimitLayer`): rmcp buffers the whole body before parsing, and axum's
  `DefaultBodyLimit` does not reach a `fallback_service`.
- **Graceful shutdown:** on SIGTERM (Unix) or Ctrl-C, `run_http` stops accepting connections and lets in-flight
  requests finish for `SHUTDOWN_GRACE` (5 s), then cancels the rmcp `cancellation_token` (`sse_shutdown`) to end
  open SSE streams, which never close on their own. That token does not close MCP sessions — never reuse it as a
  session kill switch. If connections are still open `SHUTDOWN_FORCE_AFTER` (3 s) later, the process exits anyway;
  a const assert keeps the total under Cloud Run's 10 s SIGTERM-to-SIGKILL window.
- **Never log a session id.** It is credential-equivalent; the default `RUST_LOG` filter silences rmcp's
  session manager and `error_reporting` redacts `session_id` fields.
- **Local TTS is stdio-only (security):** `tts::from_env()` is called only from `run_stdio`;
  `build_session_server` has no TTS input; keys are `Redacted` and scrubbed from upstream error text.
  Never add a code path from http mode to a TTS engine.

---

## Git Workflow

- **Never commit directly to `main`.** `main` is push-protected; a direct commit/push will be rejected. Always
  create a feature/fix branch, push it, and open a PR — even for small fixes like a dependency bump.
- If a commit is accidentally made on `main`, move it off before doing anything else: `git branch <name>` to
  capture it, `git reset --hard origin/main` to restore `main`, then `git checkout <name>`.

---

## Mandatory After Every Code Change

Run in order — fix all issues before moving on:

```bash
cargo fmt --all
cargo check
cargo clippy
cargo test
```

If a `Cargo.toml` dependency was added or removed:
```bash
cargo sort
```

---

## Skills

| Command | Purpose |
|---|---|
| `/review [target] [--iterations N] [--continue]` | Agentic review→fix loop (below). Default target: `.rs` files changed vs `main` |
| `/release [vX.Y.Z]` | Bump the version (patch +1, or an explicit `vX.Y.Z`), verify, open the bump PR, then tag to publish |
| `/orchestration` | Orchestrator playbook: drive a multi-phase rollout by spawning one subagent per phase |

### Review loop

`/review` fans out parallel Sonnet reviewers, merges their findings with an Opus synthesis step, fixes them, and
re-reviews for regressions. Security, coverage, and test writing all run inside this loop — there are no separate
commands for them.

| Agent (`.claude/agents/`) | Applies skill (`.claude/skills/`) |
|---|---|
| `review-rust` | `rust-code-review` — idioms, MCP tool-handler contract, rich text, HTTP client |
| `review-security` | `security-audit` — tokens, http auth + session binding, panics, leakage |
| `review-coverage` | `coverage-analysis` — untested branches (skipped on the final pass) |
| `synthesis-reviewer` | — dedupes and prioritizes into one feedback file |
| `code-implementator` | `test-generation` — applies fixes, writes tests, runs the full gate |

Feedback files land in `.claude/.review-cache/` (gitignored). Nothing is committed by the loop.
