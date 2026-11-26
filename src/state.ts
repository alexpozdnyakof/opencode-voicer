import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { cacheDir } from "./paths"

// Small per-user state that survives restarts, kept next to the engine and models so the
// plugin never has to edit the user's OpenCode config.
export interface State {
  voiceMode?: boolean
}

export function statePath(): string {
  return join(cacheDir, "state.json")
}

export function loadState(file = statePath()): State {
  try {
    const data = JSON.parse(readFileSync(file, "utf8"))
    return data && typeof data === "object" && typeof data.voiceMode === "boolean" ? { voiceMode: data.voiceMode } : {}
  } catch {
    return {}
  }
}

// Best effort: a read-only cache must not break dictation.
export function saveState(state: State, file = statePath()): void {
  try {
    mkdirSync(dirname(file), { recursive: true })
    const tmp = `${file}.${process.pid}.tmp`
    writeFileSync(tmp, JSON.stringify(state))
    renameSync(tmp, file)
  } catch {}
}
