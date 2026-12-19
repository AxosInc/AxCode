import { resolveConfig } from "./config"
import { openDatabase } from "./db"
import { AdminError, createAdmin, listAdmins } from "./auth"

const USAGE = `axcode site admin CLI

Usage:
  bun run server/admin-cli.ts create-admin <username>
  bun run server/admin-cli.ts list-admins
  bun run server/admin-cli.ts --help

create-admin reads the password from ADMIN_PASSWORD, or prompts twice on a TTY.
Passwords must be at least 12 characters. Usernames are 3-32 characters of a-z, 0-9, _, . or -.

Environment:
  DATABASE_PATH   SQLite file (default <site>/data/site.sqlite3)
  ADMIN_PASSWORD  Password for create-admin (non-interactive use)
`

export async function promptHidden(label: string): Promise<string> {
  const stdin = process.stdin
  if (!stdin.isTTY) throw new Error("No TTY available for a hidden prompt; set ADMIN_PASSWORD instead")
  process.stdout.write(label)
  stdin.setRawMode(true)
  stdin.resume()
  return await new Promise<string>((resolvePromise, rejectPromise) => {
    let value = ""
    const finish = (result: string | null): void => {
      stdin.removeListener("data", onData)
      stdin.setRawMode(false)
      stdin.pause()
      process.stdout.write("\n")
      if (result === null) rejectPromise(new Error("Cancelled"))
      else resolvePromise(result)
    }
    const onData = (chunk: Buffer | string): void => {
      for (const char of chunk.toString()) {
        if (char === "\r" || char === "\n") {
          finish(value)
          return
        }
        if (char === "\u0003") {
          finish(null)
          return
        }
        if (char === "\u007f" || char === "\b") {
          value = value.slice(0, -1)
          continue
        }
        value += char
      }
    }
    stdin.on("data", onData)
  })
}

export async function runCli(argv: string[]): Promise<number> {
  const [command, ...rest] = argv
  if (command === undefined || command === "--help" || command === "-h" || command === "help") {
    process.stdout.write(USAGE)
    return 0
  }

  if (command !== "create-admin" && command !== "list-admins") {
    process.stderr.write(`Unknown command: ${command}\n\n${USAGE}`)
    return 1
  }

  const config = resolveConfig()
  const db = openDatabase(config.databasePath)

  try {
    if (command === "list-admins") {
      const admins = listAdmins(db)
      if (admins.length === 0) {
        process.stdout.write("No admins configured. Run: create-admin <username>\n")
        return 0
      }
      for (const admin of admins) process.stdout.write(`${admin.username}\n`)
      return 0
    }

    const username = rest[0]
    if (username === undefined || username === "") {
      process.stderr.write(`create-admin requires a username\n\n${USAGE}`)
      return 1
    }

    let password = process.env.ADMIN_PASSWORD ?? ""
    if (password === "") {
      password = await promptHidden("Password: ")
      const confirmation = await promptHidden("Confirm password: ")
      if (password !== confirmation) {
        process.stderr.write("Passwords do not match\n")
        return 1
      }
    }

    const admin = await createAdmin(db, username, password)
    process.stdout.write(`Created admin "${admin.username}" (id ${admin.id})\n`)
    return 0
  } catch (error) {
    if (error instanceof AdminError) {
      process.stderr.write(`${error.message}\n`)
      return 1
    }
    throw error
  } finally {
    db.close()
  }
}

if (import.meta.main) {
  const code = await runCli(process.argv.slice(2))
  process.exit(code)
}
