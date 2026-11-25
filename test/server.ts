import { createServer, type Server } from "node:http"

export type Files = Record<string, Buffer>

/** Tiny static server for tests. `ranges: false` ignores Range headers like a naive host would. */
export function serve(files: Files, { ranges = true } = {}): Promise<{ url: string; close: () => Promise<void>; server: Server }> {
  const server = createServer((req, res) => {
    const body = files[req.url ?? ""]
    if (!body) {
      res.statusCode = 404
      return void res.end()
    }
    const range = ranges ? req.headers.range?.match(/^bytes=(\d+)-$/) : null
    if (range) {
      const from = Number(range[1])
      res.statusCode = 206
      res.setHeader("content-range", `bytes ${from}-${body.length - 1}/${body.length}`)
      res.setHeader("content-length", body.length - from)
      return void res.end(body.subarray(from))
    }
    res.setHeader("content-length", body.length)
    res.end(body)
  })
  return new Promise((resolve) =>
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address() as { port: number }
      resolve({ url: `http://127.0.0.1:${port}`, server, close: () => new Promise((r) => server.close(() => r())) })
    }),
  )
}
