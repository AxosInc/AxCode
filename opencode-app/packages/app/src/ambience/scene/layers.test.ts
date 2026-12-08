import { describe, expect, test } from "bun:test"
import {
  addLayer,
  addProp,
  EMPTY_SCENE,
  exportScene,
  importScene,
  layer,
  moveLayer,
  normalize,
  painted,
  prop,
  removeLayer,
  snap,
  updateLayer,
} from "./layers"

const gradient = () => layer({ id: "sky", kind: "gradient", gradient: ["#0b1024", "#1b2a4a"] })

const image = () => layer({ id: "photo", kind: "image", source: "layer://photo" })

describe("the layer stack", () => {
  test("keeps paint order dense and stable when layers are added", () => {
    const scene = addLayer(addLayer(EMPTY_SCENE, gradient()), image())
    expect(scene.layers.map((entry) => [entry.id, entry.z])).toEqual([
      ["sky", 0],
      ["photo", 1],
    ])
  })

  test("raises and lowers a layer one step at a time", () => {
    const scene = addLayer(addLayer(EMPTY_SCENE, gradient()), image())
    const raised = moveLayer(scene, "sky", "up")
    expect(raised.layers.map((entry) => entry.id)).toEqual(["photo", "sky"])

    // Already at the top: the same document comes back so nothing re-renders.
    expect(moveLayer(raised, "sky", "up")).toBe(raised)

    const lowered = moveLayer(raised, "sky", "down")
    expect(lowered.layers.map((entry) => entry.id)).toEqual(["sky", "photo"])
  })

  test("a locked layer refuses to move", () => {
    const locked = addLayer(EMPTY_SCENE, layer({ ...gradient(), locked: true }))
    const scene = addLayer(locked, image())
    expect(moveLayer(scene, "sky", "up")).toBe(scene)
  })

  test("removing a layer renumbers the rest", () => {
    const scene = addLayer(addLayer(EMPTY_SCENE, gradient()), image())
    const pruned = removeLayer(scene, "sky")
    expect(pruned.layers.map((entry) => [entry.id, entry.z])).toEqual([["photo", 0]])
  })

  test("an update clamps the values it stores", () => {
    const scene = addLayer(EMPTY_SCENE, gradient())
    const patched = updateLayer(scene, "sky", { opacity: 9, depth: -8, blur: -4 })
    expect(patched.layers[0]?.opacity).toBe(1)
    expect(patched.layers[0]?.depth).toBe(-1)
    expect(patched.layers[0]?.blur).toBe(0)
  })

  test("only visible, non-transparent layers are painted", () => {
    const scene = addLayer(addLayer(EMPTY_SCENE, layer({ ...gradient(), visible: false })), image())
    const dimmed = addLayer(scene, layer({ id: "faint", kind: "scene", opacity: 0 }))
    expect(painted(dimmed).map((entry) => entry.id)).toEqual(["photo"])
  })
})

describe("props and the snap grid", () => {
  test("a prop is clamped into the scene and keeps a usable size", () => {
    const scene = addProp(EMPTY_SCENE, prop({ id: "star", kind: "sticker", x: 4, y: -2, size: 1 }))
    expect(scene.props[0]?.x).toBe(1)
    expect(scene.props[0]?.y).toBe(0)
    expect(scene.props[0]?.size).toBe(8)
  })

  test("snapping rounds to the grid and stays inside the scene", () => {
    expect(snap(0.5, 0.5, 10, 100, 100)).toEqual({ x: 0.5, y: 0.5 })
    expect(snap(0.53, 0.47, 10, 100, 100)).toEqual({ x: 0.5, y: 0.5 })
    expect(snap(-1, 2, 10, 100, 100)).toEqual({ x: 0, y: 1 })
    // A zero grid or an unmeasured surface passes the position through unchanged.
    expect(snap(0.31, 0.62, 0, 100, 100)).toEqual({ x: 0.31, y: 0.62 })
    expect(snap(0.31, 0.62, 8, 0, 0)).toEqual({ x: 0.31, y: 0.62 })
  })
})

describe("export and import", () => {
  test("a document survives a round trip", () => {
    const scene = normalize(
      addProp(addLayer(addLayer(EMPTY_SCENE, gradient()), image()), prop({ id: "moon", kind: "sticker", text: "☾" })),
    )

    expect(importScene(exportScene(scene))).toEqual(scene)
  })

  test("an unreadable document yields nothing so the caller keeps its scene", () => {
    expect(importScene("{ not json")).toBeUndefined()
    expect(importScene('{"version":2}')).toBeUndefined()
    expect(importScene("null")).toBeUndefined()
  })

  test("a hand-edited document is clamped instead of rejected", () => {
    const handEdited = JSON.stringify({
      version: 1,
      layers: [{ id: "a", kind: "image", z: 5, opacity: 40, depth: 99, blur: -3, locked: false, visible: true }],
      props: [{ id: "p", kind: "shape", x: 9, y: -9, size: 0, rotation: 0, z: 0, locked: false }],
      hud: ["cost", "cost", "nonsense"],
      snap: 16,
    })

    const scene = importScene(handEdited)
    expect(scene?.layers[0]?.opacity).toBe(1)
    expect(scene?.layers[0]?.depth).toBe(2)
    expect(scene?.layers[0]?.blur).toBe(0)
    expect(scene?.props[0]?.x).toBe(1)
    expect(scene?.props[0]?.y).toBe(0)
    expect(scene?.props[0]?.size).toBe(8)
    expect(scene?.hud).toEqual(["cost"])
    expect(scene?.snap).toBe(16)
  })

  test("a document without a grid falls back to the default", () => {
    const scene = importScene('{"version":1,"layers":[],"props":[],"hud":[]}')
    expect(scene?.snap).toBe(8)
  })
})
