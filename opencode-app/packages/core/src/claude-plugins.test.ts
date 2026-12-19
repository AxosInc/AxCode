import { expect, test } from "bun:test"
import path from "path"
import { ClaudePlugins } from "./claude-plugins.js"

test("reads installed Claude Code plugins for the user and matching project", () => {
  const project = "D:\\work\\repo"
  const plugins = ClaudePlugins.parse(
    {
      version: 2,
      plugins: {
        "ecc@ecc": [
          {
            scope: "user",
            installPath: "C:\\Users\\Matti\\.claude\\plugins\\cache\\ecc\\ecc\\2.1.0",
            version: "2.1.0",
          },
        ],
        "local@market": [
          { scope: "project", projectPath: "D:\\work\\repo", installPath: "D:\\cache\\local" },
          { scope: "project", projectPath: "D:\\other", installPath: "D:\\cache\\other" },
        ],
        broken: [{ scope: "user" }],
      },
    },
    project,
  )

  expect(plugins.map((plugin) => plugin.name)).toEqual(["ecc", "local"])
  expect(plugins[0]).toMatchObject({ source: "ecc", scope: "user", version: "2.1.0" })
  expect(plugins[1]).toMatchObject({ source: "market", scope: "project", directory: path.resolve("D:\\cache\\local") })
})

test("does not duplicate the same install directory", () => {
  const plugins = ClaudePlugins.parse(
    {
      plugins: {
        "one@market": [{ scope: "user", installPath: "C:\\cache\\one" }],
        "two@market": [{ scope: "user", installPath: "C:\\cache\\one" }],
      },
    },
    "D:\\work",
  )

  expect(plugins).toHaveLength(1)
})

test("lists command, agent and skill roots for an installed plugin", () => {
  const roots = ClaudePlugins.roots({
    name: "ecc",
    source: "ecc",
    scope: "user",
    directory: "C:\\cache\\ecc",
  })

  expect(roots.commands).toEqual(["C:\\cache\\ecc", path.join("C:\\cache\\ecc", ".claude")])
  expect(roots.skills).toEqual([path.join("C:\\cache\\ecc", "skills"), path.join("C:\\cache\\ecc", ".claude", "skills")])
})