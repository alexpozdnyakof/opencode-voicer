#!/usr/bin/env node
// Packs a built sidecar binary into the release asset the plugin downloads and appends its checksum to SHA256SUMS.
//
//   node scripts/package-sidecar.mjs <binary> <out-dir> [platform-arch]
//
// platform-arch defaults to this machine (e.g. darwin-arm64, linux-x64) and must match `process.platform-process.arch`
// of the machines that will download it.
import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { appendFileSync, copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"

const [binary, outDir, key = `${process.platform}-${process.arch}`] = process.argv.slice(2)
if (!binary || !outDir) {
  console.error("usage: package-sidecar.mjs <binary> <out-dir> [platform-arch]")
  process.exit(2)
}

const exe = key.startsWith("win32") ? ".exe" : ""
const asset = `opencode-voicer-sidecar-${key}.tar.gz`
const staging = mkdtempSync(path.join(tmpdir(), "voicer-pack-"))
copyFileSync(binary, path.join(staging, `opencode-voicer-sidecar${exe}`))
mkdirSync(outDir, { recursive: true })
const archive = path.join(outDir, asset)
execFileSync("tar", ["-czf", archive, "-C", staging, `opencode-voicer-sidecar${exe}`])
rmSync(staging, { recursive: true, force: true })

const sha = createHash("sha256").update(readFileSync(archive)).digest("hex")
appendFileSync(path.join(outDir, "SHA256SUMS"), `${sha}  ${asset}\n`)
console.log(`${asset}  ${sha}`)
