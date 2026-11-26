# opencode-voicer

Local voice input for the **OpenCode v2** TUI. Speech never leaves your machine: a small Rust sidecar records the
microphone, detects when you stop talking and transcribes with whisper.cpp.

- **Hold space** (after `/voice`) in an empty prompt: push-to-talk. Needs a terminal that reports key release
  (Ghostty, kitty, WezTerm, iTerm2…); elsewhere it falls back to detecting the end of key auto-repeat.
- **`ctrl+g`** (`/voicer`): press once, speak, it stops when you pause. Press again to stop early.
- In hold mode the text appears phrase by phrase, each time you pause, while you are still holding space.
- **`Esc`** while recording cancels it and takes back what this dictation inserted (only if the prompt still holds exactly that; anything you edited stays).
- Text is inserted into the prompt as a draft; nothing is sent unless `submit: true`.

> Status: early. Dictation is verified by hand only on opencode 2.3.2 + macOS (Apple Silicon).
> The release workflow, the Linux/Intel builds and `opencode plugin add` from npm ran successfully in CI, but the Linux
> and Intel binaries have not been run by hand.

## Install

```bash
opencode plugin add opencode-voicer
```

Restart OpenCode, run `/voice` (the choice is remembered between launches, in `~/.cache/opencode-voicer/state.json`). On first use the plugin downloads, in the background:

1. the prebuilt sidecar for your platform from this repo's GitHub release, verified against `SHA256SUMS`;
2. a whisper model (default `small`, 465 MB) from Hugging Face, resumable and verified by SHA-256.

Both land in `~/.cache/opencode-voicer/`. When it says "voice is ready", hold space.

### Options

Set them in `~/.config/opencode/cli.json`. Use the object form of the plugin entry (`opencode plugin add` writes the plain
string form, which has no options):

```json
{ "plugins": [{ "package": "opencode-voicer", "options": { "language": "en", "voiceMode": true } }] }
```

| option | default | meaning |
|---|---|---|
| `model` | `small` | model id: `tiny-q5_1`, `base-q5_1`, `base`, `small-q5_1`, `small`, `medium-q5_0`, `turbo-q5_0`, `turbo` |
| `language` | `ru` | `ru`, `en`, … or `auto` |
| `prompt` | empty | vocabulary hint for whisper, e.g. `OpenCode, TypeScript, sidebar` |
| `mic` | system default | input device name |
| `silenceMs` | `1200` | pause that ends a phrase in `ctrl+g` mode |
| `phraseMs` | `600` | pause that ends a phrase in hold-space mode |
| `submit` | `false` | send the prompt right after inserting the text |
| `bind` | `ctrl+g` | key for toggle mode |
| `voiceMode` | `false` | default for hold-space dictation on a fresh install; the last `/voice` choice overrides it |

Environment overrides: `OPENCODE_VOICER_CACHE`, `OPENCODE_VOICER_SIDECAR` (use your own binary),
`OPENCODE_VOICER_MODEL` (use your own model file).

## Layout

| path | what |
|---|---|
| `src/tui.ts` | TUI plugin: commands, hold-space, prompt insertion |
| `src/sidecar.ts` | JSON-lines client for the sidecar |
| `src/install.ts`, `src/download.ts`, `src/models.ts` | first-run installer: verified, resumable downloads and the model catalog |
| `src/paths.ts` | where the binary and models are looked up |
| `sidecar/` | Rust: `cpal` capture, energy VAD, `whisper-rs` |
| `scripts/package-sidecar.mjs` | packs a built sidecar into a release asset |

## Development

```bash
npm ci && npm test                       # installer tests, no network needed
cd sidecar
cargo test --no-default-features         # VAD + resampler, no cmake needed
cargo build --release --features metal   # macOS (needs cmake); Linux: `cargo build --release`
```

A development build in `sidecar/target/` is picked up automatically. Link the plugin into a project with
`ln -s <this repo> .opencode/plugins/opencode-voicer`.

### Releasing

Bump `version` in `package.json`, then push a matching tag (`v0.1.0`). The release workflow builds the sidecar for
macOS (arm64, x64) and Linux (x64, arm64), publishes the GitHub release with `SHA256SUMS`, then publishes to npm
(needs the `NPM_TOKEN` secret). The plugin downloads the assets of the release that matches its own version.

## Sidecar protocol

One JSON object per line over stdin/stdout. See the header of `sidecar/src/main.rs`.
