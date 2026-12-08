# opencode-voicer

Local voice input for the **OpenCode v2** TUI. Speech never leaves your machine: a small Rust sidecar records the
microphone and transcribes it with [tinyasr](https://github.com/dkaraush/tinyasr).

- **Hold space** (after `/voice`) in an empty prompt: push-to-talk. Needs a terminal that reports key release
  (Ghostty, kitty, WezTerm, iTerm2…); elsewhere it falls back to detecting the end of key auto-repeat.
- **`ctrl+g`** (`/voicer`): press once, speak, it stops when you pause. Press again to stop early.
- In hold mode the text appears sentence by sentence while you are still holding space.
- **`Esc`** while recording cancels it and takes back what this dictation inserted (only if the prompt still holds exactly that; anything you edited stays).
- Text is inserted into the prompt as a draft; nothing is sent unless `submit: true`.

> Status: early. Dictation is verified by hand only on opencode 2.3.2 + macOS (Apple Silicon).
> The release workflow, the Linux/Intel builds and `opencode plugin add` from npm ran successfully in CI, but the Linux
> and Intel binaries have not been run by hand.

## Speech model

The speech engine is [tinyasr](https://github.com/dkaraush/tinyasr): small models (about 63M parameters, int4) that
write punctuation and capitals themselves, plus the Silero voice detector.

- **Languages:** 34, in packs of one to seven languages. English, Russian and Ukrainian share one pack; French and German
  another; and so on. Pick one with `/voice-language` (a searchable list showing which packs are already downloaded), or set
  the `language` option. Without either, the system locale decides, then English.
  English, Spanish, Italian, Portuguese, Russian, Ukrainian, French, German, Polish, Czech, Slovak, Bulgarian, Serbian
  (Cyrillic and Latin), Croatian, Bosnian, Slovenian, Macedonian, Turkish, Azerbaijani, Uzbek (Latin and Cyrillic), Arabic,
  Persian, Hindi, Marathi, Urdu, Indonesian, Malay, Vietnamese, Khmer, Korean, Chinese (Simplified and Traditional).
- **Size:** only the pack for your language is downloaded: 29 to 38 MB, about 46 MB in memory while loaded.
- **English in other packs:** a pack recognizes only its own languages, so English terms inside French, German, Polish
  and some other languages come out spelled by ear. The packs that also know English are the English+Russian+Ukrainian,
  English+Spanish+Italian+Portuguese, English+Persian, English+Khmer and Uzbek ones.
- **Speed:** loading takes about 0.1 s, so the model is read when you start dictating and dropped after five idle
  minutes. OpenCode windows you are not dictating in hold no model memory.
- **Accuracy** (word error rate on FLEURS, from the tinyasr README): Russian 5.5 %, English 7.6 %, Ukrainian 6.1 %,
  Spanish 5.2 %, German 6.9 %, French 8.4 %. Other languages are listed in the tinyasr README.
  I have only tried Russian, English and French by ear myself.
- **Limits:** no vocabulary hint, so rare terms (`sidebar`, library names) may come out spelled by ear.
- **Pinned:** the files are one commit of the tinyasr repository, mirrored in this repository's `models-4171b3a` release
  (the plugin falls back to tinyasr's own repository if that fails) and checked by SHA-256 after download.
  `scripts/mirror-models.mts` makes the mirror.

## Install

```bash
opencode plugin add opencode-voicer
```

Restart OpenCode, run `/voice` (the choice is remembered between launches, in `~/.cache/opencode-voicer/state.json`). On first use the plugin downloads, in the background:

1. the prebuilt sidecar for your platform from this repo's GitHub release, verified against `SHA256SUMS`;
2. the speech model described above, resumable and verified by SHA-256.

Both land in `~/.cache/opencode-voicer/`. When it says "voice is ready", hold space.

### Options

Set them in `~/.config/opencode/cli.json`. Use the object form of the plugin entry (`opencode plugin add` writes the plain
string form, which has no options):

```json
{ "plugins": [{ "package": "opencode-voicer", "options": { "language": "en", "voiceMode": true } }] }
```

| option | default | meaning |
|---|---|---|
| `language` | system locale | language code such as `en`, `ru`, `fr`, `zh-Hant`; `/voice-language` overrides it and is remembered |
| `mic` | system default | input device name |
| `silenceMs` | `1200` | quiet that ends a `ctrl+g` recording |
| `submit` | `false` | send the prompt right after inserting the text |
| `bind` | `ctrl+g` | key for toggle mode |
| `voiceMode` | `false` | default for hold-space dictation on a fresh install; the last `/voice` choice overrides it |

The model is read into memory when you start dictating and dropped after five idle minutes, so OpenCode windows you
are not dictating in hold no model memory.

Environment overrides: `OPENCODE_VOICER_CACHE`, `OPENCODE_VOICER_SIDECAR` (use your own binary).

## Layout

| path | what |
|---|---|
| `src/tui.ts` | TUI plugin: commands, hold-space, prompt insertion |
| `src/sidecar.ts` | JSON-lines client for the sidecar |
| `src/install.ts`, `src/download.ts`, `src/models.ts` | first-run installer: verified, resumable downloads and the pinned model files |
| `src/paths.ts` | where the binary is looked up |
| `sidecar/` | Rust: `cpal` capture and the vendored `tinyasr` library (`sidecar/vendor/`) |
| `scripts/package-sidecar.mjs` | packs a built sidecar into a release asset |

## Development

```bash
npm ci && npm test                       # installer tests, no network needed
cd sidecar
cargo test --release
cargo build --release
```

A development build in `sidecar/target/` is picked up automatically. Link the plugin into a project with
`ln -s <this repo> .opencode/plugins/opencode-voicer`.

### Releasing

Bump `version` in `package.json`, then push a matching tag (`v0.1.0`). The release workflow builds the sidecar for
macOS (arm64, x64) and Linux (x64, arm64), publishes the GitHub release with `SHA256SUMS`, then publishes to npm
(needs the `NPM_TOKEN` secret). The plugin downloads the assets of the release that matches its own version.

## Licenses

The plugin (`src/`) is MIT. The sidecar (`sidecar/`) is GPL-3.0-or-later because it includes tinyasr and uses its
models, which are GPL-3.0-or-later too. The sidecar runs as a separate process and its source is in this repository.

## Acknowledgments

Thanks to [Dmitriy Kopenkin](https://github.com/kopenkinda/) for the help with the model: his
[blah](https://github.com/kopenkinda/blah) dictation app showed that tinyasr fits this job.

The speech engine and models are [tinyasr](https://github.com/dkaraush/tinyasr) by dkaraush; voice detection is
[Silero VAD](https://github.com/snakers4/silero-vad).

## Sidecar protocol

One JSON object per line over stdin/stdout. See the header of `sidecar/src/main.rs`.
