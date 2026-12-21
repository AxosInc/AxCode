import { beforeEach, describe, expect, test } from "bun:test"
import {
  applyLookPreset,
  getAccentColor,
  getComposerBorder,
  getComposerColor,
  getComposerOpacity,
  getComposerOutlineWidth,
  getComposerRadius,
  getDialogOpacity,
  getRecoveryColor,
  getRecoveryOpacity,
  getTextColor,
  importLook,
  resetLook,
  setComposerBorder,
  setComposerOutlineWidth,
  setComposerRadius,
} from "./infinite-look"

const root = () => document.documentElement

beforeEach(() => {
  localStorage.clear()
  root().removeAttribute("style")
  delete root().dataset.colorScheme
})

describe("composer radius", () => {
  test("defaults to rounded-xl, stores pixels and clamps to the slider range", () => {
    expect(getComposerRadius()).toBe(10)
    expect(root().style.getPropertyValue("--infinite-composer-radius")).toBe("")

    setComposerRadius(18)
    expect(getComposerRadius()).toBe(18)
    expect(localStorage.getItem("infinite-composer-radius")).toBe("18")
    expect(root().style.getPropertyValue("--infinite-composer-radius")).toBe("18px")

    setComposerRadius(99)
    expect(getComposerRadius()).toBe(32)
    expect(root().style.getPropertyValue("--infinite-composer-radius")).toBe("32px")

    setComposerRadius(-4)
    expect(getComposerRadius()).toBe(0)
    expect(root().style.getPropertyValue("--infinite-composer-radius")).toBe("0px")

    setComposerRadius(10)
    expect(getComposerRadius()).toBe(10)
    expect(localStorage.getItem("infinite-composer-radius")).toBeNull()
    expect(root().style.getPropertyValue("--infinite-composer-radius")).toBe("")

    localStorage.setItem("infinite-composer-radius", "not-a-number")
    expect(getComposerRadius()).toBe(10)
  })
})

describe("composer outline width", () => {
  test("defaults to 2px, clamps to 1-4px and drives the outline shorthand", () => {
    expect(getComposerOutlineWidth()).toBe(2)

    setComposerBorder("#7c5cff")
    setComposerOutlineWidth(4)
    expect(getComposerOutlineWidth()).toBe(4)
    expect(localStorage.getItem("infinite-composer-outline-width")).toBe("4")
    expect(root().style.getPropertyValue("--infinite-composer-outline")).toStartWith("4px solid ")

    setComposerOutlineWidth(0)
    expect(getComposerOutlineWidth()).toBe(1)
    expect(root().style.getPropertyValue("--infinite-composer-outline")).toStartWith("1px solid ")

    setComposerOutlineWidth(99)
    expect(getComposerOutlineWidth()).toBe(4)

    setComposerOutlineWidth(2)
    expect(getComposerOutlineWidth()).toBe(2)
    expect(localStorage.getItem("infinite-composer-outline-width")).toBeNull()
    expect(root().style.getPropertyValue("--infinite-composer-outline")).toStartWith("2px solid ")
  })
})

describe("look presets", () => {
  test("applies the dark or light palette for the current color scheme and Default restores the look", () => {
    root().dataset.colorScheme = "dark"
    applyLookPreset("midnight")
    expect(getAccentColor()).toBe("#60a5fa")
    expect(getTextColor()).toBe("#dbeafe")
    expect(getComposerColor()).toBe("#0b1220")
    expect(getComposerBorder()).toBe("#3b82f6")
    expect(getComposerOpacity()).toBe(88)
    expect(getComposerRadius()).toBe(16)
    expect(getRecoveryColor()).toBe("#0f172a")
    expect(getRecoveryOpacity()).toBe(90)
    expect(getDialogOpacity()).toBe(94)

    root().dataset.colorScheme = "light"
    applyLookPreset("paper")
    expect(getAccentColor()).toBe("#b45309")
    expect(getTextColor()).toBe("#1c1917")
    expect(getComposerColor()).toBe("#faf7f2")
    expect(getComposerBorder()).toBe("#d6d3d1")
    expect(getComposerRadius()).toBe(8)
    expect(getComposerOutlineWidth()).toBe(1)

    applyLookPreset("default")
    expect(getAccentColor()).toBe("")
    expect(getTextColor()).toBe("")
    expect(getComposerColor()).toBe("")
    expect(getComposerBorder()).toBe("")
    expect(getComposerOpacity()).toBe(100)
    expect(getComposerRadius()).toBe(10)
    expect(getComposerOutlineWidth()).toBe(2)
    expect(getRecoveryColor()).toBe("")
    expect(getRecoveryOpacity()).toBe(100)
    expect(getDialogOpacity()).toBe(95)
    expect(localStorage.getItem("infinite-composer-radius")).toBeNull()
  })
})

describe("look files", () => {
  test("imports the new controls, keeps every value clamped, and reset removes them", async () => {
    const file = new File(
      [
        JSON.stringify({
          composerRadius: 22,
          composerOutlineWidth: 3,
          accentColor: "#22c55e",
          dialogOpacity: 80,
        }),
      ],
      "look.json",
      { type: "application/json" },
    )

    expect(await importLook(file)).toBeUndefined()
    expect(getComposerRadius()).toBe(22)
    expect(getComposerOutlineWidth()).toBe(3)
    expect(getAccentColor()).toBe("#22c55e")
    expect(getDialogOpacity()).toBe(80)

    resetLook()
    expect(getComposerRadius()).toBe(10)
    expect(getComposerOutlineWidth()).toBe(2)
    expect(getAccentColor()).toBe("")
    expect(getDialogOpacity()).toBe(95)
  })

  test("an older saved look without the new values keeps the current ones", async () => {
    setComposerRadius(22)
    setComposerOutlineWidth(3)
    setComposerBorder("#7c5cff")

    const file = new File([JSON.stringify({ accentColor: "#f97316" })], "old-look.json", {
      type: "application/json",
    })

    expect(await importLook(file)).toBeUndefined()
    expect(getComposerRadius()).toBe(22)
    expect(getComposerOutlineWidth()).toBe(3)
    expect(getComposerBorder()).toBe("#7c5cff")
    expect(getAccentColor()).toBe("#f97316")
  })

  test("rejects a file that is not a saved look", async () => {
    const file = new File(["[]"], "look.json", { type: "application/json" })
    expect(await importLook(file)).toBe("That file is not a saved look.")
  })
})
