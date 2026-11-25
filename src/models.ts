// Whisper GGML models from https://huggingface.co/ggerganov/whisper.cpp, pinned by size and SHA-256
// (the hashes are the LFS object ids Hugging Face publishes for each file).

export type ModelInfo = {
  id: string
  file: string
  bytes: number
  sha256: string
  label: string
}

export const DEFAULT_MODEL = "small"

export const MODELS: ModelInfo[] = [
  {
    id: "tiny-q5_1",
    file: "ggml-tiny-q5_1.bin",
    bytes: 32_152_673,
    sha256: "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7",
    label: "Tiny Q5_1 (31 MB) fastest, lowest accuracy",
  },
  {
    id: "base-q5_1",
    file: "ggml-base-q5_1.bin",
    bytes: 59_707_625,
    sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
    label: "Base Q5_1 (57 MB) small multilingual",
  },
  {
    id: "base",
    file: "ggml-base.bin",
    bytes: 147_951_465,
    sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    label: "Base (141 MB)",
  },
  {
    id: "small-q5_1",
    file: "ggml-small-q5_1.bin",
    bytes: 190_085_487,
    sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
    label: "Small Q5_1 (181 MB) compact Small",
  },
  {
    id: "small",
    file: "ggml-small.bin",
    bytes: 487_601_967,
    sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    label: "Small (465 MB) default, multilingual",
  },
  {
    id: "medium-q5_0",
    file: "ggml-medium-q5_0.bin",
    bytes: 539_212_467,
    sha256: "19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f",
    label: "Medium Q5_0 (514 MB) higher quality",
  },
  {
    id: "turbo-q5_0",
    file: "ggml-large-v3-turbo-q5_0.bin",
    bytes: 574_041_195,
    sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    label: "Large v3 Turbo Q5_0 (547 MB) best quality per size",
  },
  {
    id: "turbo",
    file: "ggml-large-v3-turbo.bin",
    bytes: 1_624_555_275,
    sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
    label: "Large v3 Turbo (1.5 GB)",
  },
]

/** Accepts a model id ("small"), a file name ("ggml-small.bin") or undefined (the default). */
export function resolveModel(idOrFile: string | undefined): ModelInfo {
  const wanted = (idOrFile ?? DEFAULT_MODEL).trim()
  const found = MODELS.find((m) => m.id === wanted || m.file === wanted)
  if (!found) throw new Error(`unknown model "${wanted}". Available: ${MODELS.map((m) => m.id).join(", ")}`)
  return found
}

export const modelUrl = (model: ModelInfo) =>
  process.env.OPENCODE_VOICER_MODEL_BASE
    ? `${process.env.OPENCODE_VOICER_MODEL_BASE.replace(/\/$/, "")}/${model.file}`
    : `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/${model.file}`
