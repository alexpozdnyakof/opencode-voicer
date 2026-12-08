export type Language = {
  /** What the user types or the system locale says: a BCP 47 primary tag, plus "zh-Hant". */
  code: string
  label: string
  /** Key of the model pack in PACKS. */
  pack: string
  /** The code the pack itself uses for this language. */
  model: string
}

const entry = (code: string, label: string, pack: string, model = code): Language => ({
  code,
  label,
  pack,
  model,
})

export const LANGUAGES: Language[] = [
  entry("en", "English", "en-ru-uk"),
  entry("ru", "Russian", "en-ru-uk"),
  entry("uk", "Ukrainian", "en-ru-uk"),
  entry("es", "Spanish", "en-es-it-pt"),
  entry("it", "Italian", "en-es-it-pt"),
  entry("pt", "Portuguese", "en-es-it-pt"),
  entry("fr", "French", "fr-de"),
  entry("de", "German", "fr-de"),
  entry("pl", "Polish", "pl-cs-sk"),
  entry("cs", "Czech", "pl-cs-sk"),
  entry("sk", "Slovak", "pl-cs-sk"),
  entry("bg", "Bulgarian", "bg-sr-hr-bs-sl-mk"),
  entry("sr", "Serbian (Cyrillic)", "bg-sr-hr-bs-sl-mk"),
  entry("sr-Latn", "Serbian (Latin)", "bg-sr-hr-bs-sl-mk", "sr_latn"),
  entry("hr", "Croatian", "bg-sr-hr-bs-sl-mk"),
  entry("bs", "Bosnian", "bg-sr-hr-bs-sl-mk"),
  entry("sl", "Slovenian", "bg-sr-hr-bs-sl-mk"),
  entry("mk", "Macedonian", "bg-sr-hr-bs-sl-mk"),
  entry("tr", "Turkish", "tr-az"),
  entry("az", "Azerbaijani", "tr-az"),
  entry("uz", "Uzbek (Latin)", "uz", "uz-Latn"),
  entry("uz-Cyrl", "Uzbek (Cyrillic)", "uz", "uz-Cyrl"),
  entry("ar", "Arabic", "ar"),
  entry("fa", "Persian", "en-fa"),
  entry("hi", "Hindi", "hi-mr-ur"),
  entry("mr", "Marathi", "hi-mr-ur"),
  entry("ur", "Urdu", "hi-mr-ur"),
  entry("id", "Indonesian", "id-ms"),
  entry("ms", "Malay", "id-ms"),
  entry("vi", "Vietnamese", "vi"),
  entry("km", "Khmer", "en-km"),
  entry("ko", "Korean", "ko"),
  entry("zh", "Chinese (Simplified)", "zh", "zh-Hans"),
  entry("zh-Hant", "Chinese (Traditional)", "zh", "zh-Hant"),
]

export const DEFAULT_LANGUAGE = "en"

export function findLanguage(code: string | undefined): Language | undefined {
  const wanted = code?.trim().toLowerCase()
  return wanted ? LANGUAGES.find((l) => l.code.toLowerCase() === wanted) : undefined
}

/** Maps a locale such as "ru-RU", "zh_TW" or "sr-Latn-RS" to a supported language, or undefined. */
export function fromLocale(locale: string | undefined): Language | undefined {
  const tag = locale?.split(".")[0]?.replace(/_/g, "-").trim()
  if (!tag || tag === "C" || tag === "POSIX") return undefined
  const parts = tag.split("-")
  const primary = parts[0]!.toLowerCase()
  const rest = parts.slice(1).map((p) => p.toLowerCase())
  if (primary === "zh") {
    return findLanguage(rest.some((p) => ["hant", "tw", "hk", "mo"].includes(p)) ? "zh-Hant" : "zh")
  }
  if (primary === "sr" && rest.includes("latn")) return findLanguage("sr-Latn")
  if (primary === "uz" && rest.includes("cyrl")) return findLanguage("uz-Cyrl")
  if (primary === "nb" || primary === "nn") return undefined
  return findLanguage(primary)
}

export function systemLocale(): string | undefined {
  const fromEnv = process.env.LC_ALL || process.env.LC_MESSAGES || process.env.LANG
  if (fromEnv && fromEnv !== "C" && fromEnv !== "POSIX") return fromEnv
  try {
    return Intl.DateTimeFormat().resolvedOptions().locale
  } catch {
    return undefined
  }
}

/** The choice order: what the user picked, then the plugin option, then the system locale, then English. */
export function pickLanguage(saved?: string, option?: string): Language {
  return (
    findLanguage(saved) ??
    findLanguage(option) ??
    fromLocale(option) ??
    fromLocale(systemLocale()) ??
    findLanguage(DEFAULT_LANGUAGE)!
  )
}
