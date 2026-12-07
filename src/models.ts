// The speech model: tinyasr's `en-ru-uk` recognizer and its Silero voice detector, pinned to one commit of
// https://github.com/dkaraush/tinyasr by size and SHA-256 of the gzipped files. They are unpacked after download.

export const TINYASR_COMMIT = "4171b3adb0b5fbeb99864435910d21cc40057652"

export type ModelFile = {
  /** File name after unpacking. */
  name: string
  /** Path of the gzipped file in the tinyasr repository. */
  remote: string
  bytes: number
  sha256: string
}

export const ASR: ModelFile = {
  name: "en-ru-uk.tzf",
  remote: "models/en-ru-uk.tzf.gz",
  bytes: 33_400_935,
  sha256: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
}

export const VAD: ModelFile = {
  name: "silero_vad.onnx",
  remote: "models/silero_vad.onnx.gz",
  bytes: 1_936_861,
  sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
}

export const MODEL_DIR = `tinyasr-${TINYASR_COMMIT.slice(0, 7)}`

export const modelUrl = (file: ModelFile) =>
  process.env.OPENCODE_VOICER_MODEL_BASE
    ? `${process.env.OPENCODE_VOICER_MODEL_BASE.replace(/\/$/, "")}/${file.remote.split("/").pop()}`
    : `https://raw.githubusercontent.com/dkaraush/tinyasr/${TINYASR_COMMIT}/${file.remote}`
