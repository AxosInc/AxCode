import fs from "node:fs/promises"
import path from "node:path"
import { expect } from "bun:test"
import { Effect } from "effect"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import { it } from "../../core/test/lib/effect"
import { startServer } from "./fixture/server"

type SetBot = { type: "telegram" | "discord"; token?: string; allow?: string[]; remove?: boolean }

const setBot = (base: string, headers: Record<string, string>, directory: string, body: SetBot) => {
  const url = new URL("/api/remote/bot", base)
  url.searchParams.set("location[directory]", directory)
  return Effect.promise(() =>
    fetch(url, {
      method: "POST",
      headers: { ...headers, "content-type": "application/json" },
      body: JSON.stringify(body),
    }),
  )
}

const readConfig = (file: string) =>
  Effect.promise(async () => JSON.parse(await fs.readFile(file, "utf8")) as Record<string, unknown>)

const bots = (config: Record<string, unknown>) => (config["remote"] as { bots: SetBot[] }).bots

it.live("writes a bot to the global config, keeps its token when the field is empty, and removes it", () =>
  Effect.gen(function* () {
    const tmp = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir("axcode-remote-bot-")))
    const global = path.join(tmp.path, "global")
    yield* Effect.promise(() => fs.mkdir(global, { recursive: true }))
    const server = yield* startServer(global)
    const file = path.join(global, "axcode.jsonc")

    const created = yield* setBot(server.base, server.headers, global, {
      type: "telegram",
      token: "  tok-1  ",
      allow: ["42"],
    })
    const createdBody = (yield* Effect.promise(() => created.json())) as { bots: { type: string; allow: string[] }[] }

    expect(created.status).toBe(200)
    expect(createdBody.bots).toHaveLength(1)
    expect(createdBody.bots[0]).toMatchObject({ type: "telegram", allow: ["42"] })
    // The token goes in and never comes back, not even inside the status the route answers with.
    expect(JSON.stringify(createdBody)).not.toContain("tok-1")
    expect(bots(yield* readConfig(file))[0]).toMatchObject({ type: "telegram", token: "tok-1", allow: ["42"] })

    // No token in the payload means "keep the stored one", so editing the allow list cannot drop a credential.
    const edited = yield* setBot(server.base, server.headers, global, { type: "telegram", allow: ["42", "7"] })

    expect(edited.status).toBe(200)
    expect(bots(yield* readConfig(file))[0]).toMatchObject({ token: "tok-1", allow: ["42", "7"] })

    const added = yield* setBot(server.base, server.headers, global, { type: "discord", token: "d-1", allow: [] })

    expect(added.status).toBe(200)
    expect(bots(yield* readConfig(file)).map((bot) => bot.type)).toEqual(["telegram", "discord"])

    const removed = yield* setBot(server.base, server.headers, global, { type: "telegram", remove: true })

    expect(removed.status).toBe(200)
    expect(bots(yield* readConfig(file)).map((bot) => bot.type)).toEqual(["discord"])

    // A blank token on a bot that does not exist yet is refused instead of writing an empty credential.
    const blank = yield* setBot(server.base, server.headers, global, { type: "telegram", token: "   ", allow: [] })

    expect(blank.status).toBe(400)
    expect(bots(yield* readConfig(file)).map((bot) => bot.type)).toEqual(["discord"])
  }),
)
