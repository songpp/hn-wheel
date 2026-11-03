# HN Reader

A native iOS client for [Hacker News](https://news.ycombinator.com). All logic lives in a Rust core exposed to SwiftUI through [UniFFI](https://mozilla.github.io/uniffi-rs/); the Swift layer is presentation only.

## Features

- **Top Stories** — an infinite list ranked locally with HN's gravity formula (an approximation of the front page, up to 300 stories).
- **Comment threads** — the whole tree in one request, flattened in Rust and indented by depth. Links are tappable.
- **Offline reading** — stories and comments are cached in SQLite; cached content shows instantly, then refreshes in the background.
- **AI thread summaries** — optional. Bring your own Anthropic API key (stored in the iOS Keychain). Summaries are cached per story, language and model.

Login, voting and replying are not implemented yet.

## Requirements

- macOS with Xcode (iOS 17+ SDK)
- Rust (stable) with the iOS targets:
  ```bash
  rustup target add aarch64-apple-ios aarch64-apple-ios-sim
  ```
- [XcodeGen](https://github.com/yonaskolb/XcodeGen): `brew install xcodegen`

## Build and run

```bash
# 1. Cross-compile the Rust core and generate the Swift package (ios/RustCore)
./scripts/build-rust.sh

# 2. Generate the Xcode project from ios/project.yml
xcodegen generate --spec ios/project.yml

# 3. Build for a simulator (use any iPhone simulator you have installed)
xcodebuild -project ios/HNReader.xcodeproj -scheme HNReader \
  -destination 'platform=iOS Simulator,name=iPhone 17 Pro' build
```

Or open `ios/HNReader.xcodeproj` in Xcode and run from there. Run step 1 again after any change under `rust-core/`, and step 2 after editing `ios/project.yml`.

`ios/HNReader.xcodeproj` and `ios/RustCore/` are generated and gitignored — never edit them by hand.

### Running on a device

Copy `ios/Local.xcconfig.example` to `ios/Local.xcconfig` (gitignored), set your `DEVELOPMENT_TEAM`, and regenerate the project. Simulator builds don't need this.

### AI summaries

Open a story and use the "Thread summary" card; it asks for an Anthropic API key. The key is kept in the Keychain; the Rust core holds it in memory only and calls the Anthropic API directly. Thread text is sent to Anthropic only when you tap Summarize.

## Tests

```bash
cargo test --manifest-path rust-core/Cargo.toml
cargo clippy --manifest-path rust-core/Cargo.toml -- -D warnings
```

The iOS target has no unit tests yet.

## Project layout

```
rust-core/        Rust crate — all business logic
  src/api/        Algolia and Anthropic clients
  src/store/      SQLite cache (rusqlite)
  src/model/      Domain types, comment-tree flattening
  src/ranking.rs  Front-page ranking
  src/summary.rs  Thread-summary prompt building and parsing
  src/lib.rs      UniFFI interface — the only public surface
  uniffi-bindgen/ Host-only bindings generator (separate crate on purpose)
ios/              SwiftUI app (@Observable view models, Keychain)
  project.yml     XcodeGen manifest
scripts/          build-rust.sh
```

Data sources: story lists and comment trees come from the [Algolia HN API](https://hn.algolia.com/api); summaries come from the Anthropic Messages API. See [CLAUDE.md](CLAUDE.md) for architecture rules and conventions.
