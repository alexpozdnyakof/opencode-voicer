import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { cacheDir } from "./paths"

// Small per-user state that survives restarts, kept next to the engine and models so the
// plugin never has to edit the user's OpenCode config.
export interface State {
  voiceMode?: boolean
  /** Code of the language picked with /voice-language. */
  language?: string
}

export function statePath(): string {
  return join(cacheDir, "state.json")
}

export function loadState(file = statePath()): State {
  try {
    const data = JSON.parse(readFileSync(file, "utf8"))
    const state: State = {}
    if (data && typeof data === "object") {
      if (typeof data.voiceMode === "boolean") state.voiceMode = data.voiceMode
      if (typeof data.language === "string") state.language = data.language
    }
    return state
  } catch {
    return {}
  }
}

// Merges `patch` into what is stored. Best effort: a read-only cache must not break dictation.
export function saveState(patch: State, file = statePath()): void {
  try {
    mkdirSync(dirname(file), { recursive: true })
    const tmp = `${file}.${process.pid}.tmp`
    writeFileSync(tmp, JSON.stringify({ ...loadState(file), ...patch }))
    renameSync(tmp, file)
  } catch {}
}
