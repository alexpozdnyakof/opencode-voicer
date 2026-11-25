import { spawn } from "node:child_process"
import { chmodSync, existsSync, mkdirSync, readdirSync, renameSync, rmSync } from "node:fs"
import path from "node:path"
import { download } from "./download"
import { modelUrl, type ModelInfo } from "./models"
import { cacheDir, engineDir, githubRepo, modelFile, pkg, platformKey, sidecarBinary } from "./paths"

export type Progress = (what: string, fraction: number) => void

export const sidecarAsset = () => `opencode-voicer-sidecar-${platformKey}.tar.gz`

/** Directory URL that holds the release assets (SHA256SUMS and the per-platform archives). */
export function releaseBase(): string {
  if (process.env.OPENCODE_VOICER_RELEASE_BASE) return process.env.OPENCODE_VOICER_RELEASE_BASE.replace(/\/$/, "")
  const repo = githubRepo()
  if (!repo) throw new Error("release location is not configured: add `repository` to package.json or set OPENCODE_VOICER_RELEASE_BASE")
  return `https://github.com/${repo}/releases/download/v${pkg.version}`
}

function parseSums(text: string): Map<string, string> {
  const sums = new Map<string, string>()
  for (const line of text.split("\n")) {
    const match = line.trim().match(/^([0-9a-f]{64})\s+\*?(.+)$/i)
    if (match) sums.set(match[2]!, match[1]!.toLowerCase())
  }
  return sums
}

function run(cmd: string, args: string[]): Promise<void> {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd, args, { stdio: ["ignore", "ignore", "pipe"] })
    let stderr = ""
    child.stderr.on("data", (chunk) => (stderr += chunk))
    child.on("error", reject)
    child.on("close", (code) => (code === 0 ? resolve() : reject(new Error(`${cmd} failed (${code}): ${stderr.trim()}`))))
  })
}

/** Returns the sidecar binary, downloading and verifying the prebuilt release for this platform if needed. */
export async function ensureSidecar(onProgress?: Progress): Promise<string> {
  const existing = sidecarBinary()
  if (existing) return existing

  const base = releaseBase()
  const asset = sidecarAsset()
  const sumsRes = await fetch(`${base}/SHA256SUMS`)
  if (!sumsRes.ok) throw new Error(`could not fetch ${base}/SHA256SUMS (HTTP ${sumsRes.status})`)
  const sha256 = parseSums(await sumsRes.text()).get(asset)
  if (!sha256) {
    throw new Error(`no prebuilt sidecar for ${platformKey}. Build it from source: cargo build --release in sidecar/`)
  }

  const archive = path.join(cacheDir, "downloads", pkg.version, asset)
  await download(`${base}/${asset}`, archive, { sha256, onProgress: (f) => onProgress?.("engine", f) })

  const target = engineDir()
  const staging = `${target}.tmp`
  rmSync(staging, { recursive: true, force: true })
  mkdirSync(staging, { recursive: true })
  await run("tar", ["-xzf", archive, "-C", staging])
  const name = readdirSync(staging).find((f) => f.startsWith("opencode-voicer-sidecar"))
  if (!name) throw new Error(`${asset} does not contain the sidecar binary`)
  chmodSync(path.join(staging, name), 0o755)
  rmSync(target, { recursive: true, force: true })
  mkdirSync(path.dirname(target), { recursive: true })
  renameSync(staging, target)
  rmSync(archive, { force: true })

  const binary = sidecarBinary()
  if (!binary) throw new Error("sidecar was extracted but cannot be found")
  return binary
}

/** Returns the path of the model file, downloading and verifying it first if it is not on disk. */
export async function ensureModel(model: ModelInfo, onProgress?: Progress): Promise<string> {
  const existing = modelFile(model.file)
  if (existing) return existing
  const dest = path.join(cacheDir, "models", model.file)
  await download(modelUrl(model), dest, {
    bytes: model.bytes,
    sha256: model.sha256,
    onProgress: (f) => onProgress?.("model", f),
  })
  if (!existsSync(dest)) throw new Error(`model ${model.file} is missing after download`)
  return dest
}
