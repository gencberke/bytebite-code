# Provider boundary

`Provider` is the engine-facing asynchronous boundary for provider adapters. It
accepts requests and controls and emits normalized provider events, without a
dependency on the engine or Tauri. `for_turn` freezes verified configuration at
acceptance. The Codex implementation lives in `../sphyrna-codex/`; scripted
process fixtures live in `../sphyrna-provider-test-support/`.
