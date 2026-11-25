import { spawn, type ChildProcessByStdio } from "node:child_process"
import type { Readable, Writable } from "node:stream"
import { createInterface } from "node:readline"

export type SidecarEvent = { event: string; id?: number; [key: string]: any }

/** JSON-lines client for the Rust sidecar (see sidecar/src/main.rs for the protocol). */
export class Sidecar {
  private child: ChildProcessByStdio<Writable, Readable, null> | null = null
  private nextId = 1
  private pending = new Map<number, { resolve: (e: SidecarEvent) => void; reject: (e: Error) => void }>()
  private listeners = new Set<(e: SidecarEvent) => void>()

  constructor(private readonly binary: string) {}

  get running(): boolean {
    return this.child !== null && this.child.exitCode === null
  }

  onEvent(listener: (e: SidecarEvent) => void): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  start(): Promise<void> {
    if (this.running) return Promise.resolve()
    return new Promise((resolve, reject) => {
      const child = spawn(this.binary, [], { stdio: ["pipe", "pipe", "ignore"] }) // whisper logs a lot to stderr
      this.child = child
      let ready = false
      const timer = setTimeout(() => reject(new Error("sidecar did not respond within 10 s")), 10_000)

      createInterface({ input: child.stdout }).on("line", (line) => {
        let event: SidecarEvent
        try {
          event = JSON.parse(line)
        } catch {
          return
        }
        if (event.event === "ready" && !ready) {
          ready = true
          clearTimeout(timer)
          resolve()
          return
        }
        if (event.id !== undefined && this.pending.has(event.id)) {
          const waiter = this.pending.get(event.id)!
          this.pending.delete(event.id)
          if (event.event === "error") waiter.reject(new Error(String(event.message ?? "sidecar error")))
          else waiter.resolve(event)
          return
        }
        for (const listener of this.listeners) listener(event)
      })
      child.on("error", (err) => {
        clearTimeout(timer)
        reject(err)
      })
      child.on("exit", () => {
        clearTimeout(timer)
        for (const waiter of this.pending.values()) waiter.reject(new Error("sidecar exited"))
        this.pending.clear()
        if (!ready) reject(new Error("sidecar exited during startup"))
      })
    })
  }

  request(cmd: string, fields: Record<string, unknown> = {}): Promise<SidecarEvent> {
    const child = this.child
    if (!child || !this.running) return Promise.reject(new Error("sidecar is not running"))
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject })
      child.stdin.write(JSON.stringify({ id, cmd, ...fields }) + "\n")
    })
  }

  dispose(): void {
    if (!this.child) return
    try {
      this.child.stdin.write(JSON.stringify({ cmd: "quit" }) + "\n")
    } catch {}
    const child = this.child
    setTimeout(() => child.kill(), 500).unref?.()
    this.child = null
  }
}
