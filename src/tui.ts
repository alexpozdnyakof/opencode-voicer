import { Plugin } from "@opencode/plugin/tui"
import { ensureModel, ensureSidecar } from "./install"
import { resolveModel } from "./models"
import { Sidecar } from "./sidecar"
import { loadState, saveState } from "./state"

// Plugin options (all optional): language ("ru" | "en" | "auto"), prompt (vocabulary hint for whisper),
// model (id from src/models.ts, default "small"), mic, silenceMs, phraseMs (pause that ends a phrase in
// hold mode, default 600), submit, bind, voiceMode (default for
// hold-space dictation; /voice overrides it and the choice is remembered in the cache dir).
// The sidecar and the model are downloaded on first use.
//
// Two ways to dictate:
//   • /voice turns voice mode on; then hold SPACE in an empty prompt (push-to-talk), release to insert.
//   • ctrl+g (or /voicer): press once, speak, it stops by itself when you pause. Press again to stop early.
const TAP_MS = 300 // released sooner than this = an accidental tap, recording is dropped
const REPEAT_GRACE_MS = 700 // OS auto-repeat starts ~500 ms after the first press
const REPEAT_GAP_MS = 350 // no space events for this long = key released (terminals without release events)

// Phrases whisper hallucinates on silence or noise (subtitle credits, "thanks for watching", ...). Russian entries are
// intentional: the default dictation language is Russian.
const JUNK = [
  /субтитры (сделал|создал|делал|подогнал)/i,
  /dimatorzok/i,
  /продолжение следует/i,
  /спасибо за просмотр/i,
  /thanks for watching/i,
  /подписывайтесь на канал/i,
  /редактор субтитров/i,
  /^\[?(музыка|аплодисменты|смех|тишина|music|applause)\]?\.?$/i,
]
const clean = (text: string) => (JUNK.some((re) => re.test(text.trim())) ? "" : text.trim())

// OpenCode v2 has no `client.tui`. The prompt is the focused OpenTUI textarea, so we insert into it directly.
// Verified on opencode 2.3.2; if the prompt is not focused (a dialog is open) we refuse instead of typing blindly.
type PromptInput = {
  insertText(text: string): void
  submit?: () => void
  plainText?: string
  clear?: () => void
  setText?: (text: string) => void
}

function focusedPrompt(renderer: any): PromptInput | null {
  const focused = renderer?.currentFocusedRenderable
  return focused && typeof focused.insertText === "function" ? (focused as PromptInput) : null
}

type Phase = "idle" | "recording" | "transcribing"

export default Plugin.define({
  id: "opencode.voicer",
  setup(context) {
    const opts = context.options as Record<string, any>
    const renderer = context.renderer as any
    const submit = opts.submit === true
    const silenceMs = Number(opts.silenceMs ?? 1200)
    const phraseMs = Number(opts.phraseMs ?? 600)

    let sidecar: Sidecar | null = null
    let ready: Promise<Sidecar> | null = null
    let phase: Phase = "idle"
    let autoStop = false // toggle mode: the sidecar's VAD may end the recording
    // The last /voice choice wins; the voiceMode option is only the default for a fresh install.
    let streaming = false // hold mode: finished phrases arrive while the key is still down
    let inserted = "" // what this dictation has put into the prompt so far
    let voiceMode = loadState().voiceMode ?? opts.voiceMode === true

    const toast = (message: string, variant: "info" | "success" | "error" | "warning" = "info") =>
      context.ui.toast.show({ message, variant })

    // ---------- sidecar lifecycle ----------
    function ensure(): Promise<Sidecar> {
      if (ready) return ready
      ready = (async () => {
        const info = resolveModel(opts.model ?? process.env.OPENCODE_VOICER_MODEL_ID)
        const reported = new Map<string, number>()
        const progress = (what: string, fraction: number) => {
          const step = Math.floor(fraction * 5) // report every 20%
          if (reported.get(what) === step) return
          reported.set(what, step)
          toast(`downloading ${what === "engine" ? "the speech engine" : info.file}… ${Math.round(fraction * 100)}%`, "info")
        }
        const binary = await ensureSidecar(progress)
        const model = await ensureModel(info, progress)
        const client = new Sidecar(binary)
        await client.start()
        client.onEvent((e) => {
          if (e.event === "partial" && streaming && phase !== "idle") put(clean(String(e.text ?? "")))
          else if (e.event === "speech_end" && phase === "recording" && autoStop) void finish()
          else if (e.event === "no_speech" && phase === "recording" && autoStop) {
            void cancel()
            toast("nothing heard", "warning")
          }
        })
        toast("loading the model…", "info")
        await client.request("load", { model, language: opts.language ?? "ru", prompt: opts.prompt ?? "" })
        sidecar = client
        return client
      })().catch((err) => {
        ready = null
        throw err
      })
      return ready
    }

    process.once("exit", () => sidecar?.dispose())

    // First use downloads the engine and the model, which can take a while: do it in the background
    // instead of holding a "recording" state, and tell the user when it is done.
    let preparing = false
    function prepare() {
      if (sidecar || preparing) return
      preparing = true
      ensure()
        .then(() => toast("voice is ready", "success"))
        .catch((err) => toast(err instanceof Error ? err.message : String(err), "error"))
        .finally(() => (preparing = false))
    }
    if (voiceMode) prepare() // opted in: warm the engine now so the first hold-space is not lost

    // ---------- recording ----------
    async function begin(vad: boolean, stream = false): Promise<boolean> {
      if (phase !== "idle") return false
      if (!sidecar) {
        prepare()
        return false
      }
      phase = "recording" // claim it synchronously so a second key event cannot start another recording
      autoStop = vad
      streaming = stream
      inserted = ""
      try {
        await sidecar.request("start", { vad, stream, phrase_ms: phraseMs, silence_ms: silenceMs, mic: opts.mic ?? "" })
        return true
      } catch (err) {
        phase = "idle"
        streaming = false
        toast(err instanceof Error ? err.message : String(err), "error")
        return false
      }
    }

    async function finish(): Promise<void> {
      if (phase !== "recording" || !sidecar) return
      phase = "transcribing"
      try {
        const result = await sidecar.request("stop")
        const text = clean(String(result.text ?? ""))
        if (text && !put(text)) return
        if (!inserted) return void toast("nothing heard", "warning")
        if (submit) focusedPrompt(renderer)?.submit?.()
        toast("inserted", "success")
      } catch (err) {
        toast(err instanceof Error ? err.message : String(err), "error")
      } finally {
        phase = "idle"
        streaming = false
        inserted = ""
      }
    }

    async function cancel(): Promise<void> {
      if (phase !== "recording") return
      phase = "idle"
      streaming = false
      rollback()
      try {
        await sidecar?.request("cancel")
      } catch {}
    }

    // Take back what this dictation inserted, but only if the prompt still holds exactly that:
    // anything the user typed or edited meanwhile is theirs and stays.
    function rollback() {
      const text = inserted
      inserted = ""
      if (!text) return
      const input = focusedPrompt(renderer)
      if (input && input.plainText === text && (input.clear || input.setText)) {
        if (input.clear) input.clear()
        else input.setText?.("")
      } else toast("cancelled; the text already inserted was left in the prompt", "warning")
    }

    // Phrases of one dictation are joined with a space. Returns false when nothing could be inserted.
    function put(text: string): boolean {
      if (!text) return true
      const input = focusedPrompt(renderer)
      if (!input) {
        toast(`The prompt is not focused. Text: ${text}`, "warning")
        return false
      }
      const piece = inserted ? ` ${text}` : text
      input.insertText(piece)
      inserted += piece
      return true
    }

    // ---------- toggle mode (ctrl+g, /voicer): one press, stops on its own ----------
    async function toggle() {
      if (phase === "recording") return void (await finish())
      if (phase !== "idle") return
      if (await begin(true)) toast("● REC — speak, I stop on my own. Press again to stop now", "warning")
    }

    // ---------- hold-space push-to-talk ----------
    let held = false
    let heldAt = 0
    let lastEvent = 0
    let shown = false
    let watcher: ReturnType<typeof setInterval> | null = null
    let started: Promise<boolean> = Promise.resolve(false)

    function promptIsEmpty(): boolean {
      const input = focusedPrompt(renderer)
      if (!input) return false
      return String((input as any).plainText ?? (input as any).value ?? "").length === 0
    }

    function startHold() {
      held = true
      shown = false
      heldAt = lastEvent = Date.now()
      started = begin(false, true)
      watcher = setInterval(() => {
        const now = Date.now()
        const quietFor = now - lastEvent
        // fallback for terminals that do not report key release
        if (quietFor > (now - heldAt < REPEAT_GRACE_MS ? REPEAT_GRACE_MS : REPEAT_GAP_MS)) endHold()
        else if (now - heldAt >= TAP_MS && !shown) {
          shown = true
          toast("● REC — release space when you are done", "warning")
        }
      }, 50)
    }

    function endHold() {
      if (!held) return
      held = false
      if (watcher) clearInterval(watcher)
      watcher = null
      const duration = Date.now() - heldAt
      void started.then((ok) => {
        if (!ok) return
        return duration < TAP_MS ? cancel() : finish()
      })
    }

    // Ask the terminal to report key release events (kitty keyboard protocol flag 2). Needs a capable terminal.
    try {
      const flags = Number(renderer.nativeKittyKeyboardFlags ?? 0)
      if ((flags & 2) === 0) renderer.enableKittyKeyboard?.(flags | 2)
    } catch {
      /* fall back to auto-repeat gap detection */
    }

    // After Esc the user may still be holding space: swallow its repeats so they do not start a new recording.
    let swallowing = false

    async function abort() {
      held = false
      if (watcher) clearInterval(watcher)
      watcher = null
      swallowing = true
      lastEvent = Date.now()
      await cancel()
      toast("cancelled", "info")
    }

    const keys = renderer.keyInput
    keys?.on("keypress", (key: any) => {
      if (key.name === "escape" && (phase === "recording" || held)) {
        key.preventDefault?.() // Esc stops the recording only, it must not also interrupt the session
        void abort()
        return
      }
      if (key.name !== "space" || key.ctrl || key.meta || key.shift || key.option) return
      if (swallowing) {
        if (Date.now() - lastEvent <= REPEAT_GAP_MS) {
          key.preventDefault?.()
          lastEvent = Date.now()
          return
        }
        swallowing = false // a new press after a pause
      }
      if (held) {
        key.preventDefault?.()
        lastEvent = Date.now()
        return
      }
      if (!voiceMode || phase !== "idle" || !promptIsEmpty()) return
      key.preventDefault?.() // do not type the space into the prompt
      startHold()
    })
    keys?.on("keyrelease", (key: any) => {
      if (key.name !== "space") return
      swallowing = false
      endHold()
    })

    context.keymap.layer(() => ({
      mode: "global",
      priority: 10,
      commands: [
        {
          id: "voicer.mode",
          title: "Voice: hold-space dictation on/off",
          group: "Voicer",
          palette: true,
          slash: { name: "voice" },
          enabled: () => true,
          suggested: true,
          run: () => {
            voiceMode = !voiceMode
            saveState({ voiceMode })
            if (voiceMode) prepare()
            toast(
              voiceMode ? "Voice mode on: hold space in an empty prompt" : "Voice mode off",
              voiceMode ? "success" : "info",
            )
          },
        },
        {
          id: "voicer.toggle",
          title: "Voice: start/stop recording",
          group: "Voicer",
          bind: (opts.bind as string | undefined) ?? "ctrl+g",
          palette: true,
          slash: { name: "voicer", aliases: ["v"] },
          enabled: () => true,
          run: () => void toggle(),
        },
      ],
      bindings: ["voicer.mode", "voicer.toggle"],
    }))
  },
})
