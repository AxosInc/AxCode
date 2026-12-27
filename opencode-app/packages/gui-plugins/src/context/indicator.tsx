import { Show, createMemo, createSignal, type Accessor, type ComponentProps, type JSX } from "solid-js"
import { ProgressCircle } from "@axcode/ui/progress-circle"
import { Button } from "@axcode/ui/button"
import { Dialog, DialogBody, DialogFooter, DialogHeader, DialogTitleGroup } from "@axcode/ui/dialog"
import { Menu } from "@axcode/ui/menu"
import { TextInput } from "@axcode/ui/text-input"
import { Tooltip } from "@axcode/ui/tooltip"
import { useI18n } from "@axcode/ui/context/i18n"
import { lastAssistantWithUsage } from "@axcode/client/solid"
import { usePlugin, type DialogHandle, type MountedSession } from "@axcode/plugin/gui"
import { builtinContext } from "@axcode/plugin/gui/builtin"
import { catalogModel, syncCatalog } from "./catalog"

export function SessionContextUsage(props: {
  session: MountedSession
  /** False while the session's view is detached; it loads nothing until selected again. */
  active?: boolean
  variant?: "button" | "indicator"
  placement?: ComponentProps<typeof Tooltip>["placement"]
  /** The button shows only its ring and opens the usage in a menu, so a narrow header keeps room for the title. */
  compact?: boolean
  /** The saved context-window limit, or null when each model uses its default. */
  contextLimit?: Accessor<number | null>
  /** Saves a new context-window limit; null restores each model's default. */
  onContextLimitChange?: (limit: number | null) => Promise<void>
}) {
  const ctx = usePlugin()
  const layout = ctx.layout
  const i18n = useI18n()
  const desktop = builtinContext(ctx).desktop

  const catalog = syncCatalog(
    () => props.session,
    () => props.active !== false,
  )

  const variant = createMemo(() => props.variant ?? "button")

  const messages = createMemo(() =>
    props.session.id ? props.session.server.data.session.message.list(props.session.id) : [],
  )

  const usd = createMemo(
    () =>
      new Intl.NumberFormat(i18n.locale(), {
        style: "currency",
        currency: "USD",
      }),
  )

  const info = createMemo(() =>
    props.session.id ? props.session.server.data.session.get(props.session.id) : undefined,
  )

  // Same step as the TUI: after the last completed compaction and before an undo boundary.
  const context = createMemo(() => {
    const message = lastAssistantWithUsage(messages(), info()?.revert?.messageID)

    if (!message) return
    const model = catalogModel(props.session, message.model)?.model

    const total =
      message.tokens.input +
      message.tokens.output +
      message.tokens.reasoning +
      message.tokens.cache.read +
      message.tokens.cache.write

    const limit = props.contextLimit?.() ?? model?.limit.context

    return {
      total,
      limit,
      usage: limit ? Math.round((total / limit) * 100) : null,
    }
  })

  const tokens = createMemo(() =>
    new Intl.NumberFormat(i18n.locale(), { notation: "compact", maximumFractionDigits: 0 })
      .format(context()?.total ?? 0)
      .toLocaleLowerCase(i18n.locale()),
  )

  // A root session's cost includes its subagent sessions, as in the TUI.
  const spent = createMemo(() => (props.session.id ? props.session.server.data.session.cost(props.session.id) : 0))

  const cost = createMemo(() => usd().format(spent()))

  const showCost = createMemo(() => {
    if (spent() > 0) return true
    const ref = info()?.model ?? messages().findLast((item) => item.type === "assistant")?.model

    if (ref?.providerID === "opencode-go") return false
    const model = ref ? catalogModel(props.session, ref)?.model : undefined

    if (!model) return true

    return model.cost.some((cost) => cost.input > 0 || cost.output > 0 || cost.cache.read > 0 || cost.cache.write > 0)
  })

  const openContext = () => {
    if (!props.session.id) return
    catalog.retry()
    layout.toggle(`${ctx.id}:main`, props.session)
  }

  const viewContext = () => {
    if (!props.session.id) return
    catalog.retry()
    layout.open(`${ctx.id}:main`, props.session)
  }

  const limitOption = () => {
    const limit = props.contextLimit?.() ?? null

    if (limit === null) return "default"

    if (limit === 200_000 || limit === 1_000_000) return String(limit)

    return "custom"
  }

  const openCustomLimit = () => {
    ctx.dialogs.open((dialog) => (
      <ContextLimitDialog
        dialog={dialog}
        initial={props.contextLimit?.() ?? null}
        onSave={(value) => props.onContextLimitChange?.(value) ?? Promise.resolve()}
      />
    ))
  }

  const selectLimit = (value: string) => {
    if (value === "custom") return openCustomLimit()
    const limit = value === "default" ? null : Number(value)
    void props.onContextLimitChange?.(limit)
  }

  const withLimitMenu = (trigger: JSX.Element) => {
    if (!desktop || !props.onContextLimitChange) return trigger

    return (
      <Menu.Context>
        <Menu.Context.Trigger as="div" class="inline-flex items-center">
          {trigger}
        </Menu.Context.Trigger>
        <Menu.Context.Portal>
          <Menu.Context.Content class="w-[200px] max-w-[calc(100vw-16px)]" aria-label={ctx.t("limit.title")}>
            <Menu.Group>
              <Menu.GroupLabel>{ctx.t("limit.title")}</Menu.GroupLabel>
              <Menu.RadioGroup value={limitOption()} onChange={selectLimit}>
                <Menu.RadioItem value="default" closeOnSelect>
                  {ctx.t("common.default")}
                </Menu.RadioItem>
                <Menu.RadioItem value="200000" closeOnSelect>
                  200K
                </Menu.RadioItem>
                <Menu.RadioItem value="1000000" closeOnSelect>
                  1M
                </Menu.RadioItem>
                <Menu.RadioItem value="custom" closeOnSelect>
                  {ctx.t("limit.custom")}
                </Menu.RadioItem>
              </Menu.RadioGroup>
            </Menu.Group>
          </Menu.Context.Content>
        </Menu.Context.Portal>
      </Menu.Context>
    )
  }

  const circle = () => (
    <div class="flex items-center justify-center">
      <ProgressCircle
        appearance="indicator"
        size={16}
        strokeWidth={2}
        percentage={context()?.usage ?? 0}
        style={{
          "--progress-circle-background": "var(--v2-background-bg-layer-04)",
          "--progress-circle-background-overlay": "var(--v2-overlay-simple-overlay-pressed, transparent)",
          "--progress-circle-progress": "var(--v2-icon-icon-base, var(--icon-base))",
        }}
      />
    </div>
  )

  const compactCircle = () => (
    <div class="flex items-center justify-center">
      <ProgressCircle appearance="compact" size={16} percentage={context()?.usage ?? 0} />
    </div>
  )

  const menuRow = (name: JSX.Element, value: JSX.Element) => (
    <div class="flex h-7 min-w-0 items-center gap-4 px-3 text-[13px] font-[440] leading-[var(--line-height-compact)] tracking-[-0.04px]">
      <span class="shrink-0 text-v2-text-text-muted">{name}</span>
      <span class="ml-auto min-w-0 truncate text-right tabular-nums text-v2-text-text-base">{value}</span>
    </div>
  )

  const usageMenu = () => (
    <Menu
      placement="bottom-end"
      gutter={4}
      modal={false}
      onOpenChange={(open) => {
        if (open) catalog.retry()
      }}
    >
      <Tooltip value={ctx.t("usage.view")} placement={props.placement ?? "top"}>
        <Menu.Trigger
          as={Button}
          type="button"
          variant="ghost-muted"
          class="group shrink-0"
          style={{ padding: "0 6px", color: "var(--v2-text-text-faint)" }}
          aria-label={ctx.t("usage.view")}
        >
          {compactCircle()}
        </Menu.Trigger>
      </Tooltip>
      <Menu.Portal>
        <Menu.Content class="w-[200px] max-w-[calc(100vw-16px)]" aria-label={ctx.t("usage.view")}>
          {menuRow(ctx.t("usage.tokens"), context()?.total.toLocaleString(i18n.locale()) ?? "0")}
          <Show when={showCost()}>{menuRow(ctx.t("usage.cost"), cost())}</Show>
          {menuRow(ctx.t("usage.usage"), `${context()?.usage ?? 0}%`)}
          <Menu.Separator />
          <Menu.Item onSelect={viewContext}>{ctx.t("usage.view")}</Menu.Item>
        </Menu.Content>
      </Menu.Portal>
    </Menu>
  )

  return (
    <Show when={props.session.id}>
      <Show when={!props.compact} fallback={withLimitMenu(usageMenu())}>
        <Show
          when={variant() === "indicator"}
          fallback={
            withLimitMenu(
              <Tooltip value={ctx.t("usage.toggle")} placement={props.placement ?? "top"}>
                <Button
                  type="button"
                  variant="ghost-muted"
                  class="group shrink-0"
                  style={{ padding: "0 6px", color: "var(--v2-text-text-faint)" }}
                  onClick={openContext}
                  aria-expanded={layout.state(`${ctx.id}:main`, props.session) === "visible"}
                  aria-label={ctx.t("usage.toggle")}
                >
                  <span class="flex items-center gap-2 whitespace-nowrap group-active:text-v2-text-text-muted">
                    {compactCircle()}
                    <span>{tokens()}</span>
                    <Show when={showCost()}>
                      <span aria-hidden="true" class="flex w-1.5 shrink-0 items-center justify-center">
                        ·
                      </span>
                      <span>{cost()}</span>
                    </Show>
                  </span>
                </Button>
              </Tooltip>,
            )
          }
        >
          {withLimitMenu(circle())}
        </Show>
      </Show>
    </Show>
  )
}

function ContextLimitDialog(props: {
  dialog: DialogHandle
  initial: number | null
  onSave: (limit: number) => Promise<void>
}) {
  const ctx = usePlugin()
  const [draft, setDraft] = createSignal(props.initial !== null ? String(props.initial) : "")

  const value = createMemo(() => {
    const digits = draft().trim()

    if (!/^\d+$/.test(digits)) return

    const parsed = Number(digits)

    if (!Number.isSafeInteger(parsed) || parsed < 1024) return

    return parsed
  })

  const save = () => {
    const limit = value()

    if (limit === undefined) return

    void props.onSave(limit)
    props.dialog.close()
  }

  return (
    <Dialog fit>
      <DialogHeader>
        <DialogTitleGroup title={ctx.t("limit.custom")} description={ctx.t("limit.description")} />
      </DialogHeader>
      <DialogBody>
        <div class="flex flex-col gap-2">
          <label for="context-limit-input" class="text-12-medium text-text-weak">
            {ctx.t("limit.title")}
          </label>
          <TextInput
            id="context-limit-input"
            appearance="large"
            class="!w-full self-stretch"
            dir="ltr"
            value={draft()}
            autofocus
            placeholder="262144"
            inputmode="numeric"
            spellcheck={false}
            autocomplete="off"
            invalid={draft().length > 0 && value() === undefined}
            onInput={(event) => setDraft(event.currentTarget.value.replace(/\D/g, ""))}
            onKeyDown={(event) => {
              if (event.key !== "Enter" || event.isComposing) return
              event.preventDefault()
              save()
            }}
          />
        </div>
      </DialogBody>
      <DialogFooter>
        <Button type="button" variant="neutral" onClick={() => props.dialog.close()}>
          {ctx.t("common.cancel")}
        </Button>
        <Button type="button" variant="contrast" disabled={value() === undefined} onClick={save}>
          {ctx.t("common.save")}
        </Button>
      </DialogFooter>
    </Dialog>
  )
}
