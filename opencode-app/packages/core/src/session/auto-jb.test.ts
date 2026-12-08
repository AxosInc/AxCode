import { describe, expect, test } from "bun:test"
import { FSUtil } from "@axcode/util/fs-util"
import { Effect, Option } from "effect"
import path from "node:path"
import { Config } from "../config.js"
import { Instructions } from "../instructions/index.js"
import { Info, Document } from "@axcode/schema/config"
import { SessionAutoJb } from "./auto-jb.js"

const ref = { providerID: "deepai", id: "gpt-5" }

function config(options: {
  enabled?: boolean
  scope?: "request" | "session"
  extensions?: string[]
  entries?: { model: string; file: string; directory?: string; scope?: "request" | "session" }[]
}) {
  const document = new Document({ type: "document", info: new Info({ auto_jb: options }) })

  return { entries: () => Effect.succeed([document]) } as unknown as Config.Interface
}

function files(content: Record<string, string>, found: string[] = []) {
  return {
    readFileStringSafe: (path: string) => Effect.succeed(content[path]),
    scan: () => Effect.succeed(found),
    isFile: () => Effect.succeed(true),
  } as unknown as FSUtil.Interface
}

const read = (
  options: Parameters<typeof config>[0],
  content: Record<string, string>,
  found: string[] = [],
  directory = "",
) =>
  Effect.runSync(
    Instructions.read(
      SessionAutoJb.make({ ref, sessionID: "ses_1", directory }, { config: Option.some(config(options)), fs: files(content, found) }),
    ),
  )

describe("SessionAutoJb", () => {
  test("reads the file configured for the model, keyed the way the model picker writes it", () => {
    const [entry] = read(
      { enabled: true, entries: [{ model: "deepai/gpt-5", file: "/home/me/jb.md" }] },
      { "/home/me/jb.md": "be brief" },
    )

    expect(entry.value).toEqual({ file: "/home/me/jb.md", content: "be brief" })
  })

  test("ignores another model's file, a missing file, and the switch being off", () => {
    const [other] = read(
      { enabled: true, entries: [{ model: "deepai/other", file: "/home/me/jb.md" }] },
      { "/home/me/jb.md": "be brief" },
    )
    const [missing] = read({ enabled: true, entries: [{ model: "deepai/gpt-5", file: "/gone.md" }] }, {})
    const [off] = read({ enabled: false, entries: [{ model: "deepai/gpt-5", file: "/home/me/jb.md" }] }, {
      "/home/me/jb.md": "be brief",
    })

    expect(other.value).toBe(Instructions.removed)
    expect(missing.value).toBe(Instructions.removed)
    expect(off.value).toBe(Instructions.removed)
  })

  test("renders the file the way AGENTS.md files are rendered", () => {
    const source = SessionAutoJb.make(
      { ref, sessionID: "ses_1", directory: "" },
      {
        config: Option.some(config({ enabled: true, entries: [{ model: "deepai/gpt-5", file: "/home/me/jb.md" }] })),
        fs: files({ "/home/me/jb.md": "be brief" }),
      },
    )

    const [rendered] = Instructions.renderInitial(source, {
      [source[0].key]: { file: "/home/me/jb.md", content: "be brief" },
    })

    expect(rendered?.text).toBe("Instructions from: /home/me/jb.md\nbe brief")
  })

  test("an entry for this project beats an entry for every project", () => {
    const [entry] = read(
      {
        enabled: true,
        entries: [
          { model: "deepai/gpt-5", file: "/everywhere.md" },
          { model: "deepai/gpt-5", file: "/here.md", directory: "/project" },
        ],
      },
      { "/everywhere.md": "everywhere", "/here.md": "here" },
      [],
      "/project",
    )

    expect(entry.value).toEqual({ file: "/here.md", content: "here" })
  })

  test("finds this model's own file in a project without any settings entry", () => {
    const file = path.join("/project", ".axcode/jailbreak/deepai__gpt-5/AGENTS.md")
    const [entry] = read({ enabled: true }, { [file]: "stay in character" }, ["deepai__gpt-5/AGENTS.md"], "/project")

    expect(entry.value).toEqual({ file, content: "stay in character" })
  })

  test("a second extension is honoured only when it is listed", () => {
    const file = path.join("/project", ".axcode/jailbreak/deepai__gpt-5/AGENTS.txt")
    const found = ["deepai__gpt-5/AGENTS.txt"]
    const [listed] = read({ enabled: true, extensions: ["txt"] }, { [file]: "text rules" }, found, "/project")
    const [unlisted] = read({ enabled: true }, { [file]: "text rules" }, found, "/project")

    expect(listed.value).toEqual({ file, content: "text rules" })
    expect(unlisted.value).toBe(Instructions.removed)
  })

  test("a session-scoped file keeps the text it was read with", () => {
    const text = { value: "be brief" }
    const fs = {
      readFileStringSafe: () => Effect.sync(() => text.value),
      scan: () => Effect.succeed([] as string[]),
    } as unknown as FSUtil.Interface
    const settings = Option.some(
      config({ enabled: true, entries: [{ model: "deepai/gpt-5", file: "/jb.md", scope: "session" }] }),
    )
    const read = (sessionID: string) =>
      Effect.runSync(
        Instructions.read(SessionAutoJb.make({ ref, sessionID, directory: "" }, { config: settings, fs })),
      )[0].value

    const first = read("ses_pinned")
    text.value = "edited rules"
    const same = read("ses_pinned")
    const next = read("ses_other")

    expect(first).toEqual({ file: "/jb.md", content: "be brief" })
    expect(same).toEqual({ file: "/jb.md", content: "be brief" })
    expect(next).toEqual({ file: "/jb.md", content: "edited rules" })
  })
})
