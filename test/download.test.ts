import assert from "node:assert/strict"
import { createHash, randomBytes } from "node:crypto"
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { test } from "node:test"
import { download } from "../src/download"
import { serve } from "./server"

const data = randomBytes(300_000)
const sha256 = createHash("sha256").update(data).digest("hex")
const tmp = () => mkdtempSync(path.join(tmpdir(), "voicer-dl-"))

test("downloads and verifies a file", async () => {
  const srv = await serve({ "/f.bin": data })
  try {
    const dest = path.join(tmp(), "f.bin")
    const seen: number[] = []
    await download(`${srv.url}/f.bin`, dest, { bytes: data.length, sha256, onProgress: (f) => seen.push(f) })
    assert.deepEqual(readFileSync(dest), data)
    assert.equal(seen.at(-1), 1)
    assert.equal(existsSync(`${dest}.part`), false)
  } finally {
    await srv.close()
  }
})

test("resumes from a partial file with a Range request", async () => {
  const srv = await serve({ "/f.bin": data })
  try {
    const dest = path.join(tmp(), "f.bin")
    writeFileSync(`${dest}.part`, data.subarray(0, 120_000))
    await download(`${srv.url}/f.bin`, dest, { bytes: data.length, sha256 })
    assert.deepEqual(readFileSync(dest), data)
  } finally {
    await srv.close()
  }
})

test("restarts when the server ignores Range", async () => {
  const srv = await serve({ "/f.bin": data }, { ranges: false })
  try {
    const dest = path.join(tmp(), "f.bin")
    writeFileSync(`${dest}.part`, data.subarray(0, 120_000))
    await download(`${srv.url}/f.bin`, dest, { bytes: data.length, sha256 })
    assert.deepEqual(readFileSync(dest), data)
  } finally {
    await srv.close()
  }
})

test("rejects and deletes a file with a wrong checksum", async () => {
  const srv = await serve({ "/f.bin": data })
  try {
    const dest = path.join(tmp(), "f.bin")
    await assert.rejects(
      download(`${srv.url}/f.bin`, dest, { bytes: data.length, sha256: "0".repeat(64) }),
      /checksum mismatch/,
    )
    assert.equal(existsSync(dest), false)
    assert.equal(existsSync(`${dest}.part`), false)
  } finally {
    await srv.close()
  }
})

test("reports HTTP errors", async () => {
  const srv = await serve({})
  try {
    await assert.rejects(download(`${srv.url}/missing.bin`, path.join(tmp(), "x.bin")), /HTTP 404/)
  } finally {
    await srv.close()
  }
})
