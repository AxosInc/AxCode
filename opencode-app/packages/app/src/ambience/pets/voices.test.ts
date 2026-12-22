import { describe, expect, test } from "bun:test"
import en from "@/runtime/i18n/en"
import { PET_IDS } from "../contract"
import { PET_MOMENTS, SHARED, VOICES, linesFor, petSayKey, sharedSayKey } from "./voices"

const CORE = ["hello", "idle", "petted", "trick", "thrown", "landed", "error"] as const

describe("companion voices", () => {
  test("every pet has its own voice and lines for every core moment", () => {
    for (const id of PET_IDS) {
      const voice = VOICES[id]
      expect(voice).toBeDefined()
      for (const moment of CORE) expect((voice[moment] ?? []).length).toBeGreaterThan(0)
      expect(Object.keys(voice).length).toBeGreaterThan(CORE.length)
    }
  })

  test("some lines belong to one pet only", () => {
    const snowman = new Set(VOICES.snowman.idle)
    const robot = new Set(VOICES["block-bot"].idle)
    expect([...snowman].some((line) => robot.has(line))).toBe(false)
    expect(Object.keys(VOICES.snowman).length).toBeGreaterThan(0)
  })

  test("every shared pool exists for every moment", () => {
    for (const moment of PET_MOMENTS) expect((SHARED[moment] ?? []).length).toBeGreaterThan(0)
  })

  test("every generated line is present in the English dictionary", () => {
    const dictionary = en as Record<string, string>
    for (const id of PET_IDS) {
      for (const [moment, lines] of Object.entries(VOICES[id])) {
        lines.forEach((text, index) => {
          expect(dictionary[petSayKey(id, moment as (typeof PET_MOMENTS)[number], index)]).toBe(text)
        })
      }
    }
    for (const [moment, lines] of Object.entries(SHARED)) {
      lines.forEach((text, index) => {
        expect(dictionary[sharedSayKey(moment as (typeof PET_MOMENTS)[number], index)]).toBe(text)
      })
    }
  })

  test("a pet uses its own pool when it has one and falls back to the shared pool otherwise", () => {
    const own = linesFor("frog", "snack")
    expect(own[0]).toBe(petSayKey("frog", "snack", 0))
    const shared = linesFor("block-bot", "snack")
    expect(shared[0]).toBe(sharedSayKey("snack", 0))
  })
})
