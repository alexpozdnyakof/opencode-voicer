import assert from "node:assert/strict"
import { createHash } from "node:crypto"
import { execFileSync } from "node:child_process"
import { existsSync, mkdtempSync, mkdirSync, rmSync, statSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { test } from "node:test"
import { serve } from "./server"

// paths.ts reads these at import time, so set them before importing the installer.
const cache = mkdtempSync(path.join(tmpdir(), "voicer-cache-"))
process.env.XDG_CACHE_HOME = cache
process.env.OPENCODE_VOICER_IGNORE_DEV_BUILDS = "1"
delete process.env.OPENCODE_VOICER_SIDECAR

function makeArchive(): { archive: Buffer; asset: string } {
  const work = mkdtempSync(path.join(tmpdir(), "voicer-pkg-"))
  mkdirSync(path.join(work, "in"))
  writeFileSync(path.join(work, "in", "opencode-voicer-sidecar"), "#!/bin/sh\necho fake sidecar\n")
  const out = path.join(work, "a.tar.gz")
  execFileSync("tar", ["-czf", out, "-C", path.join(work, "in"), "opencode-voicer-sidecar"])
  return { archive: Buffer.from(execFileSync("cat", [out])), asset: `opencode-voicer-sidecar-${process.platform}-${process.arch}.tar.gz` }
}

test("installs the sidecar from a release and verifies its checksum", async () => {
  const { ensureSidecar } = await import("../src/install")
  const { archive, asset } = makeArchive()
  const sums = `${createHash("sha256").update(archive).digest("hex")}  ${asset}\n`
  const srv = await serve({ "/SHA256SUMS": Buffer.from(sums), [`/${asset}`]: archive })
  process.env.OPENCODE_VOICER_RELEASE_BASE = srv.url
  try {
    const seen: string[] = []
    const binary = await ensureSidecar((what) => seen.push(what))
    assert.ok(binary.startsWith(cache), binary)
    assert.ok(statSync(binary).mode & 0o111, "binary must be executable")
    assert.ok(seen.includes("engine"))
    assert.equal(await ensureSidecar(), binary, "second call must reuse the installed binary")
  } finally {
    await srv.close()
  }
})

test("refuses a sidecar archive that does not match SHA256SUMS", async () => {
  const { ensureSidecar } = await import("../src/install")
  const { engineDir } = await import("../src/paths")
  const { archive, asset } = makeArchive()
  rmSync(engineDir(), { recursive: true, force: true }) // forget the install from the first test
  const srv = await serve({ "/SHA256SUMS": Buffer.from(`${"0".repeat(64)}  ${asset}\n`), [`/${asset}`]: archive })
  process.env.OPENCODE_VOICER_RELEASE_BASE = srv.url
  try {
    await assert.rejects(ensureSidecar(), /checksum mismatch/)
    assert.equal(existsSync(engineDir()), false, "nothing may be installed after a failed verification")
  } finally {
    await srv.close()
  }
})

test("reports a missing platform build clearly", async () => {
  const { ensureSidecar } = await import("../src/install")
  const { engineDir } = await import("../src/paths")
  rmSync(engineDir(), { recursive: true, force: true })
  const srv = await serve({ "/SHA256SUMS": Buffer.from(`${"a".repeat(64)}  opencode-voicer-sidecar-other-arch.tar.gz\n`) })
  process.env.OPENCODE_VOICER_RELEASE_BASE = srv.url
  try {
    await assert.rejects(ensureSidecar(), /no prebuilt sidecar/)
  } finally {
    await srv.close()
  }
})

test("downloads a model into the cache and reuses it", async () => {
  const { ensureModel } = await import("../src/install")
  const body = Buffer.from("fake model weights")
  const model = { id: "t", file: "ggml-test.bin", bytes: body.length, sha256: createHash("sha256").update(body).digest("hex"), label: "t" }
  const srv = await serve({ "/ggml-test.bin": body })
  process.env.OPENCODE_VOICER_MODEL_BASE = srv.url
  try {
    const first = await ensureModel(model)
    assert.ok(first.startsWith(cache))
    assert.equal(await ensureModel(model), first)
  } finally {
    await srv.close()
  }
})
