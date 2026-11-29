# HN Reader — iOS client for Hacker News

## Project Context

Native iOS Hacker News client. Business logic lives in a Rust core exposed to
SwiftUI via UniFFI. The Swift layer is presentation only.

Owner is an experienced systems engineer (Rust, C++, distributed systems,
database internals) but **new to iOS/Xcode/SwiftUI**. When touching Swift or
Xcode tooling, explain the reasoning; when touching Rust, be terse.

## Architecture

```
rust-core/          Rust workspace — all logic
  src/api/          Firebase (official) + Algolia + Anthropic Messages clients
  src/auth/         Login, session, HTML token extraction
  src/store/        SQLite cache (rusqlite), pagination, cached AI summaries
  src/model/        Domain types, comment-tree flattening
  src/summary.rs    Thread-summary prompt building + response parsing (pure)
  src/lib.rs        UniFFI interface — the ONLY public surface
  uniffi-bindgen/   Host-only bindings CLI. Separate crate on purpose:
                    keeps uniffi's `cli` feature out of hn_core's graph
                    so uniffi_bindgen is never cross-compiled for iOS.
ios/                SwiftUI app
  HNReader/         Views, @Observable view models, Keychain
  project.yml       XcodeGen manifest — EDIT THIS, never .xcodeproj
scripts/build-rust.sh   Cross-compile + generate Swift package
```

### FFI boundary rules

- Keep the boundary **coarse**. One call returns a whole page of stories, not
  one call per field. Every crossing costs a serialization round-trip.
- Comment trees are flattened in Rust into `Vec<FlatComment>` with a `depth`
  field. SwiftUI's `List` renders indentation from `depth`. Never expose a
  recursive tree across FFI.
- All errors cross as a single `HnError` enum. No `unwrap()` in code reachable
  from the FFI surface — a panic across FFI aborts the process.
- Async Rust functions map to Swift `async` via UniFFI. The Swift side must
  never block on them.

## Data sources

| Need | Source | Why |
|---|---|---|
| Story lists, comment trees | Algolia `hn.algolia.com/api/v1` | One request returns the whole tree; official API needs N+1 |
| Live scores, comment counts | Firebase `hacker-news.firebaseio.com/v0` | Algolia lags several minutes |
| Login, vote, reply | HTML scraping `news.ycombinator.com` | **No official write API exists** |
| Thread summaries (AI) | Anthropic Messages API, raw HTTP via reqwest | No Rust SDK. User-supplied key, Keychain-stored; Rust holds it in memory only |

### Write path (fragile — isolate it)

Every write is two-phase: GET the page, parse a token, then POST.

- Login: POST `/login` with `acct` / `pw` / `goto`; capture the `user` cookie.
- Vote: parse `auth` token out of the item's vote link, then GET `/vote`.
- Reply: parse hidden `hmac` and `parent` from the reply form, then POST
  `/comment`.

Token extraction lives in `src/auth/scrape.rs` and nowhere else. When HN
changes its markup only that file should need edits. Every extractor returns
`Result` with a descriptive error — never a silent empty string.

Store the session cookie in Keychain. **Never store the password.**

Rate-limit writes with exponential backoff; HN soft-blocks rapid sequences.

## Build & verify

```bash
# Rust core (run after ANY change under rust-core/)
./scripts/build-rust.sh

# Regenerate Xcode project (run after editing project.yml)
xcodegen generate --spec ios/project.yml

# Build
xcodebuild -project ios/HNReader.xcodeproj -scheme HNReader \
  -destination 'platform=iOS Simulator,name=iPhone 17' build

# Tests
cargo test --manifest-path rust-core/Cargo.toml
xcodebuild test -project ios/HNReader.xcodeproj -scheme HNReader \
  -destination 'platform=iOS Simulator,name=iPhone 17'
```

Run `cargo test` and `cargo clippy -- -D warnings` before committing Rust
changes. Run `xcodebuild build` before committing Swift changes.

## Conventions

- **Never hand-edit `ios/HNReader.xcodeproj`.** It is generated. Edit
  `ios/project.yml` and regenerate.
- Rust: `thiserror` for error types, `tracing` for logging, no `println!`.
- Swift: `@Observable` view models (not `ObservableObject`), `async/await`
  only, no Combine.
- Network calls never happen in Swift. If a view needs data, add a Rust
  function.
- Commit after each completed milestone; keep commits scoped to one layer.

## Milestones

- [x] **1** — SwiftUI only, Algolia direct, top stories list. No Rust yet.
- [x] **2** — Move networking into Rust core, wire up UniFFI build.
- [x] **3** — Comment trees, SQLite cache, offline reading.
- [ ] **4** — Login, vote, reply.
- [ ] **5** — AI features (read-only, independent of 4). Done: thread
  summaries. Not started: "why it hit the front page" one-liner, interest-tag
  filter/sort of the home list.
  Follow-up optimization: prompt caching (`cache_control`) for the Anthropic
  call. Deferred on purpose: each (story, model, language) summary is cached
  in SQLite, so the only repeat of an identical prompt is Regenerate, and a
  5-min cache write costs 1.25x input for little gain. Revisit when adding
  multi-turn follow-up questions about a thread, or once per-call token usage
  (`usage.cache_read_input_tokens`) is surfaced to measure it.

Do not start a milestone before the previous one builds and runs on a
simulator.

## Out of scope for now

Android, iPad-specific layouts, widgets, push notifications. Keep the Rust
core platform-agnostic so these stay cheap later, but do not build them.

