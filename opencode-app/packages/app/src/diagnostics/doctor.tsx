import { Button } from "@axcode/ui/button"
import { Dialog, DialogBody, DialogFooter, DialogHeader, DialogTitleGroup } from "@axcode/ui/dialog"
import { For, Show, createMemo, createSignal } from "solid-js"
import { useData } from "@/runtime/server/current"
import { useWorkspaceLocation } from "@/workspaces/location"
import { useLanguage } from "@/runtime/i18n/language"
import { showToast } from "@/shell/notifications/toast"

const sourceOrder = ["builtin", "mcp", "skill", "plugin", "marketplace", "config", "user", "project"] as const

export function DialogDoctor() {
  const data = useData()
  const workspace = useWorkspaceLocation()
  const language = useLanguage()
  const [query, setQuery] = createSignal("")

  const directory = () => workspace().directory
  const commands = createMemo(() => data.location.command.list({ directory: directory() }) ?? [])
  const skills = createMemo(() => data.location.skill.list({ directory: directory() }) ?? [])
  const agents = createMemo(() => data.location.agent.list({ directory: directory() }) ?? [])

  const matches = (value: string) => {
    const needle = query().trim().toLowerCase()

    return needle === "" || value.toLowerCase().includes(needle)
  }

  const groupedCommands = createMemo(() => {
    const visible = commands().filter((command) =>
      matches([command.name, command.description ?? "", command.plugin ?? "", command.source ?? ""].join(" ")),
    )

    return sourceOrder.flatMap((source) => {
      const commands = visible.filter((command) => (command.source ?? "builtin") === source)

      return commands.length === 0 ? [] : [{ source, commands }]
    })
  })

  const visibleSkills = createMemo(() => skills().filter((skill) => matches(`${skill.id} ${skill.name} ${skill.description ?? ""}`)))
  const visibleAgents = createMemo(() => agents().filter((agent) => matches(`${agent.name} ${agent.description ?? ""} ${agent.mode}`)))

  const report = () => {
    const lines: string[] = [
      `commands: ${commands().length}`,
      ...groupedCommands().flatMap((group) => [
        `[${group.source}]`,
        ...group.commands.map(
          (command) =>
            `  /${command.name}${command.plugin ? ` (${command.plugin})` : ""}${command.argumentHint ? ` ${command.argumentHint}` : ""}`,
        ),
      ]),
      `skills: ${visibleSkills().length}`,
      ...visibleSkills().map((skill) => `  @${skill.id}${skill.description ? ` — ${skill.description}` : ""}`),
      `agents: ${visibleAgents().length}`,
      ...visibleAgents().map((agent) => `  @${agent.name} [${agent.mode}]`),
    ]

    return lines.join("\n")
  }

  const copyText = (text: string) => {
    if (navigator.clipboard) return navigator.clipboard.writeText(text)
    const area = document.createElement("textarea")
    area.value = text
    area.style.position = "fixed"
    area.style.opacity = "0"
    document.body.appendChild(area)
    area.select()
    const ok = document.execCommand("copy")
    area.remove()

    return ok ? Promise.resolve() : Promise.reject(new Error("copy failed"))
  }

  const copy = () => {
    void copyText(report()).then(
      () => showToast({ variant: "success", title: language.t("doctor.copied") }),
      () => showToast({ variant: "error", title: language.t("doctor.copyFailed") }),
    )
  }

  return (
    <Dialog size="x-large">
      <DialogHeader>
        <DialogTitleGroup title={language.t("doctor.title")} description={language.t("doctor.description")} />
      </DialogHeader>
      <DialogBody>
        <div class="flex flex-col gap-3 text-13">
          <input
            class="w-full rounded-md border border-v2-border-border-base bg-v2-background-bg-layer-02 px-2.5 py-1.5 text-v2-text-text-base outline-none focus:border-v2-border-border-focus"
            placeholder={language.t("doctor.search")}
            value={query()}
            onInput={(event) => setQuery(event.currentTarget.value)}
          />
          <div class="flex flex-wrap gap-2 text-12 text-v2-text-text-muted">
            <span>{language.t("doctor.summary.commands")}: {commands().length}</span>
            <span>{language.t("doctor.summary.skills")}: {skills().length}</span>
            <span>{language.t("doctor.summary.agents")}: {agents().length}</span>
          </div>
          <div class="max-h-[55vh] overflow-y-auto rounded-md border border-v2-border-border-base" data-scrollable>
            <For each={groupedCommands()} fallback={<div class="p-3 text-v2-text-text-muted">{language.t("doctor.empty")}</div>}>
              {(group) => (
                <section class="border-b border-v2-border-border-base p-3 last:border-b-0">
                  <div class="mb-1.5 flex items-center gap-2 text-12 font-medium text-v2-text-text-muted">
                    <span>{language.t(`command.source.${group.source}`)}</span>
                    <span>{group.commands.length}</span>
                  </div>
                  <div class="flex flex-col gap-1">
                    <For each={group.commands}>
                      {(command) => (
                        <div class="flex flex-wrap items-baseline gap-x-2 text-13">
                          <span class="font-medium text-v2-text-text-base">/{command.name}</span>
                          <Show when={command.plugin}>
                            <span class="rounded bg-v2-background-bg-layer-03 px-1 text-11 text-v2-text-text-muted">
                              {command.plugin}
                            </span>
                          </Show>
                          <Show when={command.argumentHint}>
                            <span class="text-12 text-v2-text-text-subtle">{command.argumentHint}</span>
                          </Show>
                          <Show when={command.description}>
                            <span class="text-v2-text-text-muted">{command.description}</span>
                          </Show>
                        </div>
                      )}
                    </For>
                  </div>
                </section>
              )}
            </For>
            <section class="border-t border-v2-border-border-base p-3">
              <div class="mb-1.5 text-12 font-medium text-v2-text-text-muted">
                {language.t("doctor.section.skills")} ({visibleSkills().length})
              </div>
              <div class="flex flex-col gap-1">
                <For each={visibleSkills()} fallback={<div class="text-v2-text-text-muted">{language.t("doctor.empty")}</div>}>
                  {(skill) => (
                    <div class="flex flex-wrap items-baseline gap-x-2 text-13">
                      <span class="font-medium text-v2-text-text-base">@{skill.id}</span>
                      <span class="text-v2-text-text-muted">{skill.description}</span>
                    </div>
                  )}
                </For>
              </div>
            </section>
            <section class="border-t border-v2-border-border-base p-3">
              <div class="mb-1.5 text-12 font-medium text-v2-text-text-muted">
                {language.t("doctor.section.agents")} ({visibleAgents().length})
              </div>
              <div class="flex flex-col gap-1">
                <For each={visibleAgents()} fallback={<div class="text-v2-text-text-muted">{language.t("doctor.empty")}</div>}>
                  {(agent) => (
                    <div class="flex flex-wrap items-baseline gap-x-2 text-13">
                      <span class="font-medium text-v2-text-text-base">@{agent.name}</span>
                      <span class="text-12 text-v2-text-text-subtle">{agent.mode}</span>
                      <Show when={agent.description}>
                        <span class="text-v2-text-text-muted">{agent.description}</span>
                      </Show>
                    </div>
                  )}
                </For>
              </div>
            </section>
          </div>
        </div>
      </DialogBody>
      <DialogFooter>
        <Button variant="outline" size="small" onClick={copy}>
          {language.t("doctor.copy")}
        </Button>
      </DialogFooter>
    </Dialog>
  )
}
