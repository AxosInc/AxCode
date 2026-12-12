import { createEffect, createSignal, For, Match, onCleanup, onMount, Show, Switch, type Accessor } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import type { HudWidget } from "../contract"
import type { Layer, Prop, SceneDoc } from "./layers"
import { painted, snap, updateProp } from "./layers"
import { getMedia, mediaID } from "../persist"
import "./scene.css"

export interface SceneBackgroundProps {
  scene: Accessor<SceneDoc>
  /** Props can be dragged, resized and snapped only while the scene editor is on. */
  editing: Accessor<boolean>
  onChange: (next: SceneDoc) => void
  /** Live readouts for the HUD widgets. A widget with no value is not drawn, so an empty readout never lies. */
  hud?: Accessor<Partial<Record<HudWidget, string>>>
}

/** How far the pointer parallax moves a layer at depth 1, in CSS pixels. */
const PARALLAX = 26

/**
 * The multi-layer background: a fixed stack behind the whole window, the decorative props above it, and the optional
 * HUD readouts on top. Everything is drawn from the scene document, so export, import and persistence need no renderer
 * knowledge.
 */
export function SceneBackground(props: SceneBackgroundProps) {
  const language = useLanguage()
  const [shift, setShift] = createSignal({ x: 0, y: 0 })

  createEffect(() => {
    if (typeof window === "undefined") return

    const move = (event: PointerEvent) => {
      setShift({
        x: (event.clientX / Math.max(1, window.innerWidth) - 0.5) * 2,
        y: (event.clientY / Math.max(1, window.innerHeight) - 0.5) * 2,
      })
    }

    window.addEventListener("pointermove", move, { passive: true })
    onCleanup(() => window.removeEventListener("pointermove", move))
  })

  return (
    <div class="scene-root" data-component="scene-background" aria-hidden="true">
      <For each={painted(props.scene())}>
        {(entry) => (
          <div
            class="scene-layer"
            data-layer={entry.id}
            data-kind={entry.kind}
            style={{
              "z-index": `${entry.z}`,
              opacity: `${entry.opacity}`,
              filter: entry.blur > 0 ? `blur(${entry.blur}px)` : undefined,
              transform: `translate3d(${shift().x * entry.depth * PARALLAX}px, ${shift().y * entry.depth * PARALLAX}px, 0) scale(1.04)`,
            }}
          >
            <LayerBody layer={entry} />
          </div>
        )}
      </For>

      <For each={props.scene().props}>
        {(entry) => (
          <SceneProp
            entry={entry}
            scene={props.scene}
            editing={props.editing}
            onChange={props.onChange}
            label={language.t("ambience.scene.prop")}
          />
        )}
      </For>

      <Show when={props.scene().hud.length > 0}>
        <div class="scene-hud">
          <For each={props.scene().hud}>
            {(widget) => (
              <span class="scene-hud-widget" data-widget={widget}>
                {props.hud?.()[widget] ?? "—"}
              </span>
            )}
          </For>
        </div>
      </Show>
    </div>
  )
}

function LayerBody(props: { layer: Layer }) {
  const [source, setSource] = createSignal<string | undefined>(props.layer.source)

  // Bytes live in IndexedDB, so a `layer://` reference becomes an object URL once and is revoked with the layer.
  createEffect(() => {
    const layer = props.layer
    const id = mediaID(layer.source)

    if (!id) {
      setSource(layer.source)

      return
    }

    let url: string | undefined
    let disposed = false
    void getMedia(id).then((blob) => {
      if (!blob || disposed) return
      url = URL.createObjectURL(blob)
      setSource(url)
    })
    onCleanup(() => {
      disposed = true

      if (url) URL.revokeObjectURL(url)
    })
  })

  return (
    <Switch>
      <Match when={props.layer.kind === "gradient"}>
        <div
          class="scene-fill"
          style={{
            background: `linear-gradient(180deg, ${(props.layer.gradient ?? []).join(", ") || "transparent"})`,
          }}
        />
      </Match>
      <Match when={props.layer.kind === "image" || props.layer.kind === "gif"}>
        <Show when={source()}>{(src) => <img class="scene-fill" src={src()} alt="" draggable={false} />}</Show>
      </Match>
      <Match when={props.layer.kind === "video"}>
        <Show when={source()}>
          {(src) => <video class="scene-fill" src={src()} autoplay muted loop playsinline />}
        </Show>
      </Match>
      <Match when={props.layer.kind === "scene"}>
        <div class="scene-fill scene-animated" />
      </Match>
      <Match when={props.layer.kind === "particles"}>
        <div class="scene-fill scene-stars" />
      </Match>
    </Switch>
  )
}

function SceneProp(props: {
  entry: Prop
  scene: Accessor<SceneDoc>
  editing: Accessor<boolean>
  onChange: (next: SceneDoc) => void
  label: string
}) {
  const [gesture, setGesture] = createSignal<"move" | "resize" | undefined>()
  let host: HTMLDivElement | undefined

  onMount(() => {
    const move = (event: PointerEvent) => {
      const mode = gesture()
      const box = host?.parentElement?.getBoundingClientRect()

      if (!mode || !box) return
      const x = (event.clientX - box.left) / Math.max(1, box.width)
      const y = (event.clientY - box.top) / Math.max(1, box.height)
      const scene = props.scene()
      const point = snap(x, y, scene.snap, box.width, box.height)

      if (mode === "move") {
        props.onChange(updateProp(scene, props.entry.id, { x: point.x, y: point.y }))

        return
      }

      const size = Math.max(8, Math.round((point.x - props.entry.x) * box.width))
      props.onChange(updateProp(scene, props.entry.id, { size }))
    }

    const stop = () => setGesture(undefined)

    window.addEventListener("pointermove", move)
    window.addEventListener("pointerup", stop)
    onCleanup(() => {
      window.removeEventListener("pointermove", move)
      window.removeEventListener("pointerup", stop)
    })
  })

  return (
    <div
      ref={host}
      class="scene-prop"
      data-prop={props.entry.id}
      data-kind={props.entry.kind}
      data-locked={props.entry.locked ? "true" : undefined}
      style={{
        left: `${props.entry.x * 100}%`,
        top: `${props.entry.y * 100}%`,
        "z-index": `${props.entry.z + 100}`,
        width: `${props.entry.size}px`,
        height: `${props.entry.size}px`,
        rotate: `${props.entry.rotation}deg`,
      }}
      aria-label={props.label}
      onPointerDown={(event) => {
        if (!props.editing() || props.entry.locked) return
        event.preventDefault()
        setGesture("move")
      }}
    >
      <Show when={props.entry.kind === "sticker" || props.entry.kind === "glyph"}>
        <span class="scene-prop-glyph">{props.entry.text ?? "✦"}</span>
      </Show>
      <Show when={props.entry.kind === "shape"}>
        <span class="scene-prop-shape" />
      </Show>
      <Show when={props.editing() && !props.entry.locked}>
        <span
          class="scene-prop-handle"
          onPointerDown={(event) => {
            event.preventDefault()
            event.stopPropagation()
            setGesture("resize")
          }}
        />
      </Show>
    </div>
  )
}

/** The preset documents the Ambience page offers as a starting point. */
export const SCENE_PRESETS: ReadonlyArray<{ id: string; name: string; scene: SceneDoc }> = [
  {
    id: "midnight",
    name: "Midnight",
    scene: {
      version: 1,
      snap: 8,
      hud: ["cost", "tokens"],
      props: [],
      layers: [
        { id: "sky", kind: "gradient", z: 0, opacity: 1, depth: 0, blur: 0, locked: true, visible: true, gradient: ["#070b18", "#101a33", "#1b2745"] },
        { id: "stars", kind: "particles", z: 1, opacity: 0.8, depth: 0.3, blur: 0, locked: true, visible: true },
      ],
    },
  },
  {
    id: "frost",
    name: "Frost",
    scene: {
      version: 1,
      snap: 8,
      hud: [],
      props: [{ id: "flake", kind: "sticker", x: 0.18, y: 0.22, size: 64, rotation: 0, z: 0, locked: false, text: "❄" }],
      layers: [
        { id: "ice", kind: "gradient", z: 0, opacity: 1, depth: 0, blur: 0, locked: true, visible: true, gradient: ["#dfe9f5", "#b8cde3", "#8fb0cf"] },
      ],
    },
  },
]
