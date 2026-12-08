import assert from "node:assert/strict"
import { mkdtempSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { test } from "node:test"
import { loadState, saveState } from "../src/state"

const file = () => join(mkdtempSync(join(tmpdir(), "ocv-state-")), "sub", "state.json")

test("a missing file means no saved choice", () => {
  assert.deepEqual(loadState(file()), {})
})

test("the choice round-trips, including false", () => {
  const f = file()
  saveState({ voiceMode: true }, f)
  assert.equal(loadState(f).voiceMode, true)
  saveState({ voiceMode: false }, f)
  assert.equal(loadState(f).voiceMode, false)
})

test("garbage in the file is ignored", () => {
  const f = file()
  saveState({ voiceMode: true }, f)
  writeFileSync(f, "{not json")
  assert.deepEqual(loadState(f), {})
  writeFileSync(f, JSON.stringify({ voiceMode: "yes" }))
  assert.deepEqual(loadState(f), {})
})

test("saving one field keeps the others", () => {
  const f = file()
  saveState({ voiceMode: true }, f)
  saveState({ language: "fr" }, f)
  assert.deepEqual(loadState(f), { voiceMode: true, language: "fr" })
})
