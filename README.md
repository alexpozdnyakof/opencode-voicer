# opencode-voicer

Local voice input for the **OpenCode v2** TUI. Speech never leaves your machine: a small Rust sidecar records the
microphone, detects when you stop talking and transcribes with whisper.cpp.

- **Hold space** (after `/voice`) in an empty prompt: push-to-talk. Needs a terminal that reports key release
  (Ghostty, kitty, WezTerm, iTerm2…); elsewhere it falls back to detecting the end of key auto-repeat.
- **`ctrl+g`** (`/voicer`): press once, speak, it stops when you pause.
- Text is inserted into the prompt as a draft; nothing is sent unless `submit: true`.

> Status: early. Verified on opencode 2.3.2 + macOS. The sidecar builds on Linux but is untested there.

## Layout

| path | what |
|---|---|
| `src/tui.ts` | TUI plugin: commands, hold-space, prompt insertion |
| `src/sidecar.ts` | JSON-lines client for the sidecar |
| `src/paths.ts` | where the sidecar binary and models are looked up |
| `sidecar/` | Rust: `cpal` capture, energy VAD, `whisper-rs` |

## Development

```bash
cd sidecar
cargo test --no-default-features        # VAD + resampler, no cmake needed
cargo build --release --features metal  # macOS, needs cmake; Linux: plain `cargo build --release`
```

Link the plugin into a project: `ln -s <this repo> .opencode/plugins/opencode-voicer`.
Model: put `ggml-small.bin` into `~/.cache/opencode-voicer/models/` (or set `OPENCODE_VOICER_MODEL`).
Binary: `OPENCODE_VOICER_SIDECAR=/path/to/opencode-voicer-sidecar` overrides the lookup.

## Sidecar protocol

One JSON object per line over stdin/stdout. See the header of `sidecar/src/main.rs`.
