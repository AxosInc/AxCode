import { describe, expect, test } from "bun:test"
import {
  DEFAULT_PETS,
  PET_COLOR_KEYS,
  PET_IDS,
  clampPetColors,
  clampPets,
  isHexColor,
  type PetsTuning,
} from "../contract"
import { PALETTES, PETS, resolveSkin, skin } from "./roster"

const COLUMNS = 9

const ROWS = 8

const CELLS = /^[#o.-]+$/

describe("pet roster", () => {
  test("PET_IDS names every roster pet once, in roster order", () => {
    expect(PETS.map((entry) => entry.id)).toEqual([...PET_IDS])
    expect(new Set(PETS.map((entry) => entry.id)).size).toBe(PETS.length)
  })

  test("every grid is eight rows of nine cells drawn from the four cell kinds", () => {
    for (const entry of PETS) {
      expect(entry.grid).toHaveLength(ROWS)

      for (const row of entry.grid) {
        expect(row).toHaveLength(COLUMNS)
        expect(row).toMatch(CELLS)
      }
    }
  })

  test("every pet offers three skins, each one present in a palette with valid hex colours", () => {
    const palettes = Object.values(PALETTES).flat()

    for (const entry of PETS) {
      expect(entry.skins).toHaveLength(3)
      expect(new Set(entry.skins.map((candidate) => candidate.id)).size).toBe(entry.skins.length)

      for (const candidate of entry.skins) {
        expect(palettes).toContain(candidate)

        for (const key of PET_COLOR_KEYS) expect(isHexColor(candidate[key])).toBe(true)
      }
    }
  })
})

describe("pet colour overrides", () => {
  test("an override replaces only the slots it names and keeps the rest of the skin", () => {
    const base = skin("snowman", "classic")
    const resolved = resolveSkin("snowman", "classic", { body: "#112233", eye: "#ffffff" })

    expect(resolved.body).toBe("#112233")
    expect(resolved.eye).toBe("#ffffff")
    expect(resolved.belly).toBe(base.belly)
    expect(resolved.accent).toBe(base.accent)
    expect(resolveSkin("snowman", "classic", undefined)).toBe(base)
  })

  test("clampPetColors drops bad hex values, unknown pets and empty entries", () => {
    expect(
      clampPetColors({
        snowman: { body: "#AABBCC", belly: "red", accent: "#12345", eye: "#00ff00" },
        "not-a-pet": { body: "#ffffff" },
        slime: { body: "nope" },
      }),
    ).toEqual({ snowman: { body: "#aabbcc", eye: "#00ff00" } })
    expect(clampPetColors(undefined)).toEqual({})
  })

  test("clampPets carries the sanitised colours alongside the clamped tuning", () => {
    const stored: PetsTuning = {
      ...DEFAULT_PETS,
      chosen: ["crab"],
      colors: { crab: { accent: "#FF8800", body: "bad" } },
    }

    expect(clampPets(stored).colors).toEqual({ crab: { accent: "#ff8800" } })
  })
})
