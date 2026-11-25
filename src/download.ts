import { createHash } from "node:crypto"
import { createReadStream, createWriteStream, existsSync, mkdirSync, renameSync, statSync, unlinkSync } from "node:fs"
import path from "node:path"
import { once } from "node:events"

export type DownloadOptions = {
  /** Expected size in bytes. Enables resuming and a cheap sanity check. */
  bytes?: number
  /** Expected SHA-256 (hex). A mismatch deletes the file and throws. */
  sha256?: string
  onProgress?: (fraction: number) => void
}

export async function sha256File(file: string): Promise<string> {
  const hash = createHash("sha256")
  for await (const chunk of createReadStream(file)) hash.update(chunk as Buffer)
  return hash.digest("hex")
}

/** Downloads `url` to `dest` with resume support (`dest.part`) and optional SHA-256 verification. */
export async function download(url: string, dest: string, options: DownloadOptions = {}): Promise<void> {
  mkdirSync(path.dirname(dest), { recursive: true })
  const part = `${dest}.part`
  let have = existsSync(part) ? statSync(part).size : 0
  if (options.bytes !== undefined && have > options.bytes) {
    unlinkSync(part)
    have = 0
  }

  if (options.bytes === undefined || have < options.bytes) {
    const res = await fetch(url, { headers: have > 0 ? { Range: `bytes=${have}-` } : {}, redirect: "follow" })
    if (!res.ok || !res.body) throw new Error(`download failed: HTTP ${res.status} for ${url}`)
    // 200 instead of 206 means the server ignored the Range header: start over.
    const resumed = res.status === 206 && have > 0
    if (!resumed) have = 0
    const length = Number(res.headers.get("content-length") ?? 0)
    const total = options.bytes ?? (length ? have + length : 0)

    const out = createWriteStream(part, { flags: resumed ? "a" : "w" })
    try {
      for await (const chunk of res.body as unknown as AsyncIterable<Uint8Array>) {
        if (!out.write(chunk)) await once(out, "drain")
        have += chunk.length
        if (total) options.onProgress?.(Math.min(have / total, 1))
      }
    } finally {
      out.end()
      await once(out, "close")
    }
  }

  if (options.bytes !== undefined && statSync(part).size !== options.bytes) {
    throw new Error(`download incomplete: got ${statSync(part).size} of ${options.bytes} bytes (run again to resume)`)
  }
  if (options.sha256) {
    const actual = await sha256File(part)
    if (actual !== options.sha256) {
      unlinkSync(part)
      throw new Error(`checksum mismatch for ${path.basename(dest)}: expected ${options.sha256}, got ${actual}`)
    }
  }
  renameSync(part, dest)
}
