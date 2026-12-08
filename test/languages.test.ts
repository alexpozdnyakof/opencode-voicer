import assert from "node:assert/strict"
import { test } from "node:test"
import { findLanguage, fromLocale, LANGUAGES, pickLanguage } from "../src/languages"
import { PACKS } from "../src/models"

test("every language points at a known pack", () => {
  for (const l of LANGUAGES) assert.ok(PACKS[l.pack], `${l.code} -> ${l.pack}`)
})

test("maps system locales to languages", () => {
  assert.equal(fromLocale("ru_RU.UTF-8")?.code, "ru")
  assert.equal(fromLocale("en-US")?.code, "en")
  assert.equal(fromLocale("zh-TW")?.code, "zh-Hant")
  assert.equal(fromLocale("zh_CN.UTF-8")?.code, "zh")
  assert.equal(fromLocale("sr-Latn-RS")?.code, "sr-Latn")
  assert.equal(fromLocale("C"), undefined)
  assert.equal(fromLocale("xx-YY"), undefined)
})

test("a saved choice beats the option, which beats the locale", () => {
  process.env.LC_ALL = "de_DE.UTF-8"
  assert.equal(pickLanguage("fr", "ru").code, "fr")
  assert.equal(pickLanguage(undefined, "ru").code, "ru")
  assert.equal(pickLanguage(undefined, undefined).code, "de")
  assert.equal(pickLanguage("nope", "also-nope").code, "de")
  process.env.LC_ALL = "xx_YY"
  assert.equal(pickLanguage().code, "en", "unsupported locale falls back to English")
  assert.equal(findLanguage("RU")?.code, "ru")
})
