import { afterEach, describe, expect, it } from "bun:test"
import { createServer, type Server } from "node:http"
import { SidecarCredentials } from "../service/sidecar-credentials"
import { sendContinue } from "./continue-session"

const open: Server[] = []

async function capture() {
  const seen: { method?: string; url?: string; authorization?: string; body?: string } = {}
  const server = createServer((req, res) => {
    seen.method = req.method
    seen.url = req.url
    seen.authorization = req.headers.authorization
    const chunks: Buffer[] = []

    req.on("data", (chunk: Buffer) => chunks.push(chunk))
    req.on("end", () => {
      seen.body = Buffer.concat(chunks).toString("utf8")
      res.writeHead(200, { "content-type": "application/json" })
      res.end("{}")
    })
  })
  open.push(server)
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", () => resolve()))
  const address = server.address() as { port: number }

  return { seen, url: `http://127.0.0.1:${address.port}` }
}

afterEach(() => {
  open.splice(0).forEach((server) => server.close())
  SidecarCredentials.set(undefined as never)
})

describe("sendContinue", () => {
  // A subagent's run is not always one the engine can resume; the fallback is the same `continue` prompt a user would
  // send, so the server starts the next step on the fresh address.
  it("posts one continue prompt to the session on the sidecar, with its credential", async () => {
    const { seen, url } = await capture()

    SidecarCredentials.set({ url, password: "secret" } as never)

    expect(await sendContinue("ses_abc")).toBe(true)
    expect(seen.method).toBe("POST")
    expect(seen.url).toBe("/api/session/ses_abc/prompt")
    expect(JSON.parse(seen.body ?? "{}")).toEqual({ text: "continue" })
    expect(seen.authorization).toBe(`Basic ${Buffer.from("opencode:secret").toString("base64")}`)
  })

  it("answers false without a sidecar, so a chat is never reported resumed", async () => {
    expect(await sendContinue("ses_abc")).toBe(false)
  })
})
