// Copies the pinned tinyasr model files into a GitHub release of this repository, so installs do not depend on the
// upstream repository staying as it is. Every file is checked against the size and SHA-256 in src/models.ts first.
//
//   npx tsx scripts/mirror-models.mts [--upload]
//
// Without --upload it only downloads and verifies. With it, it creates the release `models-<commit>` (if missing)
// and uploads the files with `gh`.
import { execFileSync } from "node:child_process"
import { mkdirSync, statSync } from "node:fs"
import path from "node:path"
import { download } from "../src/download"
import { MODEL_DIR, PACKS, TINYASR_COMMIT, VAD } from "../src/models"
import { githubRepo, root } from "../src/paths"

const upload = process.argv.includes("--upload")
const repo = githubRepo()
if (!repo) throw new Error("package.json has no GitHub repository")
const tag = `models-${TINYASR_COMMIT.slice(0, 7)}`
const dir = path.join(root, "dist", tag)
mkdirSync(dir, { recursive: true })

const files = [...Object.values(PACKS), VAD]
const assets: string[] = []
for (const file of files) {
  const asset = file.remote.split("/").pop()!
  const dest = path.join(dir, asset)
  console.log(`${asset} (${(file.bytes / 1e6).toFixed(1)} MB)`)
  await download(`https://raw.githubusercontent.com/dkaraush/tinyasr/${TINYASR_COMMIT}/${file.remote}`, dest, {
    bytes: file.bytes,
    sha256: file.sha256,
  })
  assets.push(dest)
}
console.log(`verified ${assets.length} files in ${dir}`)

if (upload) {
  const notes = [
    `Model files from https://github.com/dkaraush/tinyasr at commit ${TINYASR_COMMIT}, unchanged.`,
    "They are licensed GPL-3.0-or-later like tinyasr itself; the license text is in `sidecar/LICENSE`.",
    "The opencode-voicer plugin downloads the one it needs from here and checks its SHA-256.",
  ].join("\n")
  const exists = (() => {
    try {
      execFileSync("gh", ["release", "view", tag, "-R", repo], { stdio: "ignore" })
      return true
    } catch {
      return false
    }
  })()
  if (!exists) {
    execFileSync("gh", ["release", "create", tag, "-R", repo, "--title", `Models ${MODEL_DIR}`, "--notes", notes], { stdio: "inherit" })
  }
  for (const asset of assets) {
    console.log(`uploading ${path.basename(asset)} (${(statSync(asset).size / 1e6).toFixed(1)} MB)`)
    execFileSync("gh", ["release", "upload", tag, asset, "-R", repo, "--clobber"], { stdio: "inherit" })
  }
  console.log(`https://github.com/${repo}/releases/tag/${tag}`)
}
