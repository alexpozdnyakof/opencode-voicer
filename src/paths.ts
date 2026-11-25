import { existsSync } from "node:fs"
import { homedir } from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")
const exe = process.platform === "win32" ? ".exe" : ""

export const cacheDir = path.join(process.env.XDG_CACHE_HOME ?? path.join(homedir(), ".cache"), "opencode-voicer")

export function sidecarBinary(): string | null {
  const candidates = [
    process.env.OPENCODE_VOICER_SIDECAR,
    path.join(cacheDir, "engine", `${process.platform}-${process.arch}`, `opencode-voicer-sidecar${exe}`),
    // development builds
    path.join(root, "sidecar", "target", "release", `opencode-voicer-sidecar${exe}`),
    path.join(root, "sidecar", "target", "debug", `opencode-voicer-sidecar${exe}`),
  ]
  return candidates.find((c): c is string => !!c && existsSync(c)) ?? null
}

export function modelFile(name = "ggml-small.bin"): string | null {
  const candidates = [
    process.env.OPENCODE_VOICER_MODEL,
    path.join(cacheDir, "models", name),
    // models already downloaded by the standalone `voicer` service
    path.join(homedir(), ".local", "share", "voicer", "models", name),
  ]
  return candidates.find((c): c is string => !!c && existsSync(c)) ?? null
}
