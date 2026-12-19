export * as ConfigLsp from "./config.js"

import type { Entry as ConfigEntry } from "@axcode/schema/config"

export interface BuiltinServer {
  readonly name: string
  readonly command: readonly string[]
  readonly extensions: readonly string[]
}

export interface ServerConfig {
  readonly name: string
  readonly command: readonly string[]
  readonly extensions: readonly string[]
  readonly env: Readonly<Record<string, string>>
  readonly initialization?: Readonly<Record<string, unknown>>
  readonly builtin: boolean
}

export interface Resolved {
  readonly enabled: boolean
  readonly servers: readonly ServerConfig[]
}

export const builtins: readonly BuiltinServer[] = [
  {
    name: "deno",
    command: ["deno", "lsp"],
    extensions: [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".json", ".jsonc"],
  },
  {
    name: "typescript",
    command: ["typescript-language-server", "--stdio"],
    extensions: [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts"],
  },
  { name: "vue", command: ["vue-language-server", "--stdio"], extensions: [".vue"] },
  {
    name: "eslint",
    command: ["vscode-eslint-language-server", "--stdio"],
    extensions: [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".vue"],
  },
  {
    name: "oxlint",
    command: ["oxlint", "--lsp"],
    extensions: [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".vue", ".astro", ".svelte"],
  },
  {
    name: "biome",
    command: ["biome", "lsp-proxy"],
    extensions: [".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts", ".json", ".jsonc", ".css", ".vue", ".svelte"],
  },
  { name: "gopls", command: ["gopls"], extensions: [".go"] },
  { name: "ruby-lsp", command: ["ruby-lsp"], extensions: [".rb", ".rake", ".gemspec", ".ru"] },
  { name: "ty", command: ["ty", "server"], extensions: [".py", ".pyi"] },
  { name: "pyright", command: ["pyright-langserver", "--stdio"], extensions: [".py", ".pyi"] },
  { name: "elixir-ls", command: ["elixir-ls"], extensions: [".ex", ".exs"] },
  { name: "zls", command: ["zls"], extensions: [".zig", ".zon"] },
  { name: "csharp", command: ["csharp-ls"], extensions: [".cs", ".csx"] },
  { name: "razor", command: ["razor-language-server", "--stdio"], extensions: [".razor", ".cshtml"] },
  { name: "fsharp", command: ["fsautocomplete"], extensions: [".fs", ".fsi", ".fsx", ".fsscript"] },
  { name: "sourcekit-lsp", command: ["sourcekit-lsp"], extensions: [".swift", ".m", ".mm", ".objc", ".objcpp"] },
  { name: "rust", command: ["rust-analyzer"], extensions: [".rs"] },
  {
    name: "clangd",
    command: ["clangd", "--background-index"],
    extensions: [".c", ".cpp", ".cc", ".cxx", ".c++", ".h", ".hpp", ".hh", ".hxx", ".h++"],
  },
  { name: "svelte", command: ["svelteserver", "--stdio"], extensions: [".svelte"] },
  { name: "astro", command: ["astro-ls", "--stdio"], extensions: [".astro"] },
  { name: "jdtls", command: ["jdtls"], extensions: [".java"] },
  { name: "kotlin-ls", command: ["kotlin-language-server"], extensions: [".kt", ".kts"] },
  { name: "yaml-ls", command: ["yaml-language-server", "--stdio"], extensions: [".yaml", ".yml"] },
  { name: "lua-ls", command: ["lua-language-server"], extensions: [".lua"] },
  { name: "php intelephense", command: ["intelephense", "--stdio"], extensions: [".php"] },
  { name: "prisma", command: ["prisma-language-server", "--stdio"], extensions: [".prisma"] },
  { name: "dart", command: ["dart", "language-server"], extensions: [".dart"] },
  { name: "ocaml-lsp", command: ["ocamllsp"], extensions: [".ml", ".mli"] },
  { name: "bash", command: ["bash-language-server", "start"], extensions: [".sh", ".bash", ".zsh", ".ksh"] },
  { name: "terraform", command: ["terraform-ls", "serve"], extensions: [".tf", ".tfvars"] },
  { name: "texlab", command: ["texlab"], extensions: [".tex", ".bib", ".sty", ".cls", ".ltx"] },
  { name: "dockerfile", command: ["docker-langserver", "--stdio"], extensions: [".dockerfile"] },
  { name: "gleam", command: ["gleam", "lsp"], extensions: [".gleam"] },
  { name: "clojure-lsp", command: ["clojure-lsp"], extensions: [".clj", ".cljs", ".cljc", ".edn"] },
  { name: "nixd", command: ["nixd"], extensions: [".nix"] },
  { name: "tinymist", command: ["tinymist"], extensions: [".typ", ".typc"] },
  { name: "haskell-language-server", command: ["haskell-language-server-wrapper", "--lsp"], extensions: [".hs", ".lhs"] },
  {
    name: "julials",
    command: ["julia", "--project=.", "-e", "using LanguageServer; runserver()"],
    extensions: [".jl"],
  },
]

type Override = {
  readonly command?: readonly string[]
  readonly extensions?: readonly string[]
  readonly disabled?: boolean
  readonly env?: Readonly<Record<string, string>>
  readonly initialization?: Readonly<Record<string, unknown>>
}

const languageIds: Readonly<Record<string, string>> = {
  ".ts": "typescript",
  ".tsx": "typescriptreact",
  ".mts": "typescript",
  ".cts": "typescript",
  ".js": "javascript",
  ".jsx": "javascriptreact",
  ".mjs": "javascript",
  ".cjs": "javascript",
  ".json": "json",
  ".jsonc": "jsonc",
  ".vue": "vue",
  ".svelte": "svelte",
  ".astro": "astro",
  ".go": "go",
  ".py": "python",
  ".pyi": "python",
  ".rs": "rust",
  ".c": "c",
  ".h": "c",
  ".cpp": "cpp",
  ".cc": "cpp",
  ".cxx": "cpp",
  ".c++": "cpp",
  ".hpp": "cpp",
  ".hh": "cpp",
  ".hxx": "cpp",
  ".h++": "cpp",
  ".cs": "csharp",
  ".csx": "csharp",
  ".fs": "fsharp",
  ".fsi": "fsharp",
  ".fsx": "fsharp",
  ".fsscript": "fsharp",
  ".java": "java",
  ".kt": "kotlin",
  ".kts": "kotlin",
  ".rb": "ruby",
  ".rake": "ruby",
  ".gemspec": "ruby",
  ".ru": "ruby",
  ".php": "php",
  ".lua": "lua",
  ".zig": "zig",
  ".zon": "zig",
  ".yaml": "yaml",
  ".yml": "yaml",
  ".sh": "shellscript",
  ".bash": "shellscript",
  ".zsh": "shellscript",
  ".ksh": "shellscript",
  ".tf": "terraform",
  ".tfvars": "terraform",
  ".tex": "latex",
  ".bib": "bibtex",
  ".sty": "latex",
  ".cls": "latex",
  ".ltx": "latex",
  ".dockerfile": "dockerfile",
  ".gleam": "gleam",
  ".clj": "clojure",
  ".cljs": "clojure",
  ".cljc": "clojure",
  ".edn": "clojure",
  ".nix": "nix",
  ".typ": "typst",
  ".typc": "typst",
  ".hs": "haskell",
  ".lhs": "haskell",
  ".jl": "julia",
  ".ex": "elixir",
  ".exs": "elixir",
  ".ml": "ocaml",
  ".mli": "ocaml",
  ".swift": "swift",
  ".m": "objective-c",
  ".mm": "objective-cpp",
  ".objc": "objective-c",
  ".objcpp": "objective-cpp",
  ".prisma": "prisma",
  ".dart": "dart",
  ".razor": "razor",
  ".cshtml": "razor",
}

export function languageId(filePath: string, extensions: readonly string[]) {
  const lower = filePath.toLowerCase()
  const extension = extensions
    .map((item) => item.toLowerCase())
    .filter((item) => lower.endsWith(item))
    .sort((left, right) => right.length - left.length)[0]
  if (!extension) {
    const base = lower.slice(lower.lastIndexOf("/") + 1).slice(lower.lastIndexOf("\\") + 1)
    if (base === "dockerfile" || base === "containerfile") return "dockerfile"
    return "plaintext"
  }
  return languageIds[extension] ?? extension.slice(extension.lastIndexOf(".") + 1) ?? "plaintext"
}

export function matchesServer(server: ServerConfig, filePath: string) {
  const lower = filePath.toLowerCase()
  if (server.extensions.some((extension) => extension.length > 0 && lower.endsWith(extension.toLowerCase()))) return true
  if (server.name === "dockerfile" && /[\\/](dockerfile|containerfile)$/.test(lower)) return true
  return false
}

export function resolve(entries: readonly ConfigEntry[]): Resolved {
  let kind: "none" | "boolean" | "record" = "none"
  let enabled = false
  let overrides = new Map<string, Override>()

  for (const entry of entries) {
    if (entry.type !== "document") continue
    const value = entry.info.lsp
    if (value === undefined) continue
    if (typeof value === "boolean") {
      kind = "boolean"
      enabled = value
      overrides = new Map()
      continue
    }
    const next = kind === "record" ? new Map(overrides) : new Map<string, Override>()
    for (const [name, raw] of Object.entries(value)) {
      const previous = next.get(name)
      if ("command" in raw) {
        next.set(name, {
          command: [...raw.command],
          extensions: raw.extensions ? [...raw.extensions] : previous?.extensions,
          disabled: raw.disabled ?? previous?.disabled,
          env: raw.env ? { ...previous?.env, ...raw.env } : previous?.env,
          initialization: raw.initialization
            ? { ...previous?.initialization, ...raw.initialization }
            : previous?.initialization,
        })
        continue
      }
      next.set(name, { ...previous, disabled: true })
    }
    kind = "record"
    enabled = true
    overrides = next
  }

  if (kind === "none" || !enabled) return { enabled: false, servers: [] }

  const builtinByName = new Map(builtins.map((server) => [server.name, server]))
  const servers: ServerConfig[] = []

  for (const builtin of builtins) {
    const override = overrides.get(builtin.name)
    if (override?.disabled) continue
    servers.push({
      name: builtin.name,
      command: override?.command ?? builtin.command,
      extensions: override?.extensions ?? builtin.extensions,
      env: override?.env ?? {},
      ...(override?.initialization ? { initialization: override.initialization } : {}),
      builtin: true,
    })
  }

  for (const [name, override] of overrides) {
    if (builtinByName.has(name) || override.disabled || !override.command) continue
    servers.push({
      name,
      command: override.command,
      extensions: override.extensions ?? [],
      env: override.env ?? {},
      ...(override.initialization ? { initialization: override.initialization } : {}),
      builtin: false,
    })
  }

  servers.sort((left, right) => left.name.localeCompare(right.name))
  return { enabled: true, servers }
}
