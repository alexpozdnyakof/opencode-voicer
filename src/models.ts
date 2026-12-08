// Speech models: tinyasr recognizers (each covers a few languages) and the Silero voice detector, pinned to one
// commit of https://github.com/dkaraush/tinyasr by size and SHA-256 of the gzipped files. They are unpacked after
// download. Only the pack for the chosen language is ever downloaded.

export const TINYASR_COMMIT = "4171b3adb0b5fbeb99864435910d21cc40057652"

export type ModelFile = {
  /** File name after unpacking. */
  name: string
  /** Path of the gzipped file in the tinyasr repository. */
  remote: string
  bytes: number
  sha256: string
}

const pack = (id: string, bytes: number, sha256: string): ModelFile => ({
  name: `${id}.tzf`,
  remote: `models/${id}.tzf.gz`,
  bytes,
  sha256,
})

export const PACKS: Record<string, ModelFile> = {
  "ar": pack("ar", 31_288_207, "5fe1ead077de58c3ad899b9ca8f25bf64797872ca8f8a380d41a8ed927e8cbb4"),
  "bg-sr-hr-bs-sl-mk": pack("bg-sr-hr-bs-sl-mk", 36_792_926, "633afa5ce0d5f8395bf340c40d74135e8c688e9039d7a29b2f3793ceb1fe55a9"),
  "en-es-it-pt": pack("en-es-it-pt", 32_201_841, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20"),
  "en-fa": pack("en-fa", 30_111_631, "026ec5da9f9eede7619f2c18e1fe2766a389dd6368f998572d2edc7cb9e36411"),
  "en-km": pack("en-km", 30_127_841, "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590"),
  "en-ru-uk": pack("en-ru-uk", 33_400_935, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"),
  "fr-de": pack("fr-de", 32_274_593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226"),
  "hi-mr-ur": pack("hi-mr-ur", 31_845_599, "5f537351717b1770462a9d5b5c073e02a8f861b7610afcf517f7b7127cff3840"),
  "id-ms": pack("id-ms", 31_307_751, "6182c427226c7ac59e92690fb86cde8414eba8ecb41af1d048bfb19d0e552756"),
  "ko": pack("ko", 37_771_646, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0"),
  "pl-cs-sk": pack("pl-cs-sk", 31_813_790, "571550b959e5214de3d8426db75cf108eda63bb532795200c32f0838fbb91849"),
  "tr-az": pack("tr-az", 31_313_514, "84120b4649fa4d0d44888ef149d03cac9e4cdfd895d3dd17739f07cc63c85f67"),
  "uz": pack("uz", 34_192_850, "525696fb30a35ca5adb5615faec55553f451b9c2aa5401b33fa15bec2ae833b6"),
  "vi": pack("vi", 36_794_081, "3181dd5e2382c447fb09e204b90dd43f5cf93d44dab32ee20bb2b162cee139bb"),
  "zh": pack("zh", 37_248_441, "5c381dab6ed388ac485c957835e3fe0d67edaebf00c98163b0666dabab478eea"),
}

export const VAD: ModelFile = {
  name: "silero_vad.onnx",
  remote: "models/silero_vad.onnx.gz",
  bytes: 1_936_861,
  sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
}

export const MODEL_DIR = `tinyasr-${TINYASR_COMMIT.slice(0, 7)}`

const upstream = (file: ModelFile) =>
  `https://raw.githubusercontent.com/dkaraush/tinyasr/${TINYASR_COMMIT}/${file.remote}`

/**
 * Where to download a file from, in the order to try: this project's release (`models-<commit>`), then the tinyasr
 * repository. OPENCODE_VOICER_MODEL_BASE (comma-separated directories) replaces both, for tests and mirrors.
 */
export function modelUrls(file: ModelFile, repo: string | null): string[] {
  const name = file.remote.split("/").pop()!
  const override = process.env.OPENCODE_VOICER_MODEL_BASE
  if (override) return override.split(",").map((base) => `${base.trim().replace(/\/$/, "")}/${name}`)
  const mirror = repo ? [`https://github.com/${repo}/releases/download/models-${TINYASR_COMMIT.slice(0, 7)}/${name}`] : []
  return [...mirror, upstream(file)]
}
