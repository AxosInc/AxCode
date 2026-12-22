/**
 * The multi-layer background as data: a stack of layers, the decorative props the user drags around, the optional
 * HUD widgets, and the snap grid they all obey.
 *
 * The document is plain JSON so it can be exported, imported and stored as-is. Every mutator returns a new document
 * and leaves the old one alone, and every reader tolerates a document written by an older build.
 */

import { Option, Schema } from "effect"
import {
  DEFAULT_SNAP,
  DEPTH_LIMIT,
  isHudWidget,
  LAYER_KINDS,
  OPACITY_LIMIT,
  PROP_KINDS,
  SNAP,
  type HudWidget,
  type LayerKind,
  type PropKind,
} from "../contract"

export interface Layer {
  readonly id: string
  readonly kind: LayerKind
  /** Paint order, lowest first. Always renumbered to 0..n-1 by `normalize`. */
  readonly z: number
  readonly opacity: number
  /** Parallax multiplier: 0 pins the layer to the window, 1 tracks the scroll. */
  readonly depth: number
  /** `layer://<id>` for stored bytes, a URL, or a named generated scene. */
  readonly source?: string
  /** Stops for a `gradient` layer, top to bottom. */
  readonly gradient?: readonly string[]
  readonly blur: number
  readonly locked: boolean
  readonly visible: boolean
}

export interface Prop {
  readonly id: string
  readonly kind: PropKind
  /** Position across the scene, 0 at the start edge and 1 at the end edge. */
  readonly x: number
  readonly y: number
  /** Size in CSS pixels, so a prop keeps its look across window sizes. */
  readonly size: number
  readonly rotation: number
  readonly z: number
  readonly locked: boolean
  readonly text?: string
}

export interface SceneDoc {
  readonly version: 1
  readonly layers: readonly Layer[]
  readonly props: readonly Prop[]
  readonly hud: readonly HudWidget[]
  readonly snap: number
}

export const EMPTY_SCENE: SceneDoc = { version: 1, layers: [], props: [], hud: [], snap: DEFAULT_SNAP }

const KindSchema = Schema.Literals(LAYER_KINDS)

const PropKindSchema = Schema.Literals(PROP_KINDS)

const SnapSchema = Schema.Literals(SNAP)

const LayerSchema = Schema.Struct({
  id: Schema.String,
  kind: KindSchema,
  z: Schema.Number,
  opacity: Schema.Number,
  depth: Schema.Number,
  source: Schema.optional(Schema.String),
  gradient: Schema.optional(Schema.Array(Schema.String)),
  blur: Schema.Number,
  locked: Schema.Boolean,
  visible: Schema.Boolean,
})

const PropSchema = Schema.Struct({
  id: Schema.String,
  kind: PropKindSchema,
  x: Schema.Number,
  y: Schema.Number,
  size: Schema.Number,
  rotation: Schema.Number,
  z: Schema.Number,
  locked: Schema.Boolean,
  text: Schema.optional(Schema.String),
})

const SceneSchema = Schema.Struct({
  version: Schema.Literal(1),
  layers: Schema.Array(LayerSchema),
  props: Schema.Array(PropSchema),
  // Widget names are filtered after decoding, so one stale name in a saved document cannot discard the scene.
  hud: Schema.Array(Schema.String),
  snap: Schema.optional(SnapSchema),
})

export function layer(input: Partial<Layer> & Pick<Layer, "id" | "kind">): Layer {
  return {
    ...input,
    z: input.z ?? 0,
    opacity: clampRange(OPACITY_LIMIT, input.opacity ?? 1),
    depth: clampRange(DEPTH_LIMIT, input.depth ?? 0.2),
    blur: Math.max(0, input.blur ?? 0),
    locked: input.locked ?? false,
    visible: input.visible ?? true,
  }
}

export function prop(input: Partial<Prop> & Pick<Prop, "id" | "kind">): Prop {
  return {
    ...input,
    x: clampRange([0, 1], input.x ?? 0.5),
    y: clampRange([0, 1], input.y ?? 0.5),
    size: Math.max(8, input.size ?? 48),
    rotation: input.rotation ?? 0,
    z: input.z ?? 0,
    locked: input.locked ?? false,
  }
}

/** Renumbers layers and props so their `z` is a dense 0..n-1 in the order they paint. */
export function normalize(scene: SceneDoc): SceneDoc {
  return {
    ...scene,
    layers: order(scene.layers),
    props: order(scene.props),
  }
}

function order<T extends { readonly z: number }>(items: readonly T[]): readonly T[] {
  return items
    .map((item, index) => ({ item, index }))
    .toSorted((a, b) => a.item.z - b.item.z || a.index - b.index)
    .map((entry, index) => ({ ...entry.item, z: index }))
}

export function addLayer(scene: SceneDoc, next: Layer): SceneDoc {
  return normalize({ ...scene, layers: [...scene.layers, { ...next, z: scene.layers.length }] })
}

export function addProp(scene: SceneDoc, next: Prop): SceneDoc {
  return normalize({ ...scene, props: [...scene.props, { ...next, z: scene.props.length }] })
}

export function removeLayer(scene: SceneDoc, id: string): SceneDoc {
  return normalize({ ...scene, layers: scene.layers.filter((candidate) => candidate.id !== id) })
}

export function removeProp(scene: SceneDoc, id: string): SceneDoc {
  return normalize({ ...scene, props: scene.props.filter((candidate) => candidate.id !== id) })
}

export function updateLayer(scene: SceneDoc, id: string, patch: Partial<Omit<Layer, "id">>): SceneDoc {
  return normalize({
    ...scene,
    layers: scene.layers.map((candidate) => (candidate.id === id ? layer({ ...candidate, ...patch }) : candidate)),
  })
}

export function updateProp(scene: SceneDoc, id: string, patch: Partial<Omit<Prop, "id">>): SceneDoc {
  return normalize({
    ...scene,
    props: scene.props.map((candidate) => (candidate.id === id ? prop({ ...candidate, ...patch }) : candidate)),
  })
}

/** Moves a layer one step up (toward the front) or down. A locked layer stays where it is. */
export function moveLayer(scene: SceneDoc, id: string, direction: "up" | "down"): SceneDoc {
  const current = scene.layers.find((candidate) => candidate.id === id)

  if (!current || current.locked) return scene
  const sorted = order(scene.layers)
  const index = sorted.findIndex((candidate) => candidate.id === id)
  const target = direction === "up" ? index + 1 : index - 1

  if (target < 0 || target >= sorted.length) return scene

  const swapped = sorted.map((candidate, position) =>
    position === index ? sorted[target] : position === target ? sorted[index] : candidate,
  )

  return normalize({ ...scene, layers: swapped.map((candidate, position) => ({ ...candidate, z: position })) })
}

/** Rounds a scene-relative position to the grid, expressed as a fraction so the grid stays square on any width. */
export function snap(x: number, y: number, grid: number, width: number, height: number) {
  if (grid <= 0 || width <= 0 || height <= 0) return { x: clampRange([0, 1], x), y: clampRange([0, 1], y) }

  return {
    x: clampRange([0, 1], Math.round((x * width) / grid) * grid / width),
    y: clampRange([0, 1], Math.round((y * height) / grid) * grid / height),
  }
}

export function exportScene(scene: SceneDoc) {
  return JSON.stringify(normalize(scene), undefined, 2)
}

/**
 * Reads a document written by `exportScene`, or by a user's hand. An unreadable document yields `undefined` so the
 * caller keeps the scene it already has; a readable one has every number clamped, so a hand-edited value cannot
 * reach the renderer as `Infinity` or a negative opacity.
 */
export function importScene(text: string): SceneDoc | undefined {
  let parsed: unknown

  try {
    parsed = JSON.parse(text)
  } catch {
    return undefined
  }

  const decoded = Schema.decodeUnknownOption(SceneSchema)(parsed)

  if (Option.isNone(decoded)) return undefined

  const value = decoded.value

  return normalize({
    version: 1,
    layers: value.layers.map((entry) =>
      layer({
        ...entry,
        opacity: clampRange(OPACITY_LIMIT, entry.opacity),
        depth: clampRange(DEPTH_LIMIT, entry.depth),
        blur: Math.max(0, entry.blur),
      }),
    ),
    props: value.props.map((entry) =>
      prop({
        ...entry,
        x: clampRange([0, 1], entry.x),
        y: clampRange([0, 1], entry.y),
        size: Math.max(8, entry.size),
      }),
    ),
    hud: [...new Set(value.hud)].filter(isHudWidget),
    snap: value.snap ?? DEFAULT_SNAP,
  })
}

/** The layers the renderer paints this frame, back to front, skipping hidden ones. */
export function painted(scene: SceneDoc) {
  return order(scene.layers).filter((entry) => entry.visible && entry.opacity > 0)
}

function clampRange(range: readonly [number, number], value: number) {
  if (!Number.isFinite(value)) return range[0]

  return Math.min(range[1], Math.max(range[0], value))
}
