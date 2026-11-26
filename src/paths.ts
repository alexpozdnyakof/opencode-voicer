import { existsSync, readFileSync } from "node:fs"
import { homedir } from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"

export const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")
export const pkg = JSON.parse(readFileSync(path.join(root, "package.json"), "utf8")) as {
  version: string
  repository?: { url?: string } | string
}

const exe = process.platform === "win32" ? ".exe" : ""
const binaryName = `opencode-voicer-sidecar${exe}`

export const cacheDir =
  process.env.OPENCODE_VOICER_CACHE ?? path.join(process.env.XDG_CACHE_HOME ?? path.join(homedir(), ".cache"), "opencode-voicer")
export const platformKey = `${process.platform}-${process.arch}`

/** Where a downloaded release of the sidecar for this plugin version lives. */
export const engineDir = () => path.join(cacheDir, "engine", pkg.version, platformKey)

export function sidecarBinary(): string | null {
  const candidates = [
    process.env.OPENCODE_VOICER_SIDECAR,
    // development builds first: in a checkout they are newer than any released engine in the cache,
    // and published packages do not ship `sidecar/`, so users never hit this
    ...(process.env.OPENCODE_VOICER_IGNORE_DEV_BUILDS
      ? []
      : [
          path.join(root, "sidecar", "target", "release", binaryName),
          path.join(root, "sidecar", "target", "debug", binaryName),
        ]),
    path.join(engineDir(), binaryName),
  ]
  return candidates.find((c): c is string => !!c && existsSync(c)) ?? null
}

export function modelFile(name: string): string | null {
  const candidates = [
    process.env.OPENCODE_VOICER_MODEL,
    path.join(cacheDir, "models", name),
    // models already downloaded by the standalone `voicer` service
    path.join(homedir(), ".local", "share", "voicer", "models", name),
  ]
  return candidates.find((c): c is string => !!c && existsSync(c)) ?? null
}

/** `owner/name` of the GitHub repository that hosts releases, from package.json. */
export function githubRepo(): string | null {
  const url = typeof pkg.repository === "string" ? pkg.repository : pkg.repository?.url
  return url?.match(/github\.com[/:]([^/]+\/[^/.]+)/)?.[1] ?? null
}
