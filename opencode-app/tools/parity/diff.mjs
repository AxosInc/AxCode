import { readFileSync, writeFileSync } from "node:fs"
import { decodePng, encodePng } from "./png.mjs"

export function diffPngFiles(expectedPath, actualPath, diffPath, options = {}) {
  const threshold = options.threshold ?? 0
  const expected = decodePng(readFileSync(expectedPath))
  const actual = decodePng(readFileSync(actualPath))
  const width = Math.max(expected.width, actual.width)
  const height = Math.max(expected.height, actual.height)
  const sizeMatches = expected.width === actual.width && expected.height === actual.height
  const out = new Uint8Array(width * height * 4)
  let differing = 0
  let maxChannelDelta = 0
  let minX = width
  let minY = height
  let maxX = -1
  let maxY = -1

  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const inExpected = x < expected.width && y < expected.height
      const inActual = x < actual.width && y < actual.height
      const dst = (y * width + x) * 4
      let delta = 0
      let baseR = 0
      let baseG = 0
      let baseB = 0
      if (inExpected) {
        const src = (y * expected.width + x) * 4
        baseR = expected.data[src]
        baseG = expected.data[src + 1]
        baseB = expected.data[src + 2]
      }
      if (inExpected && inActual) {
        const src = (y * actual.width + x) * 4
        delta = Math.max(
          Math.abs(expected.data[(y * expected.width + x) * 4] - actual.data[src]),
          Math.abs(expected.data[(y * expected.width + x) * 4 + 1] - actual.data[src + 1]),
          Math.abs(expected.data[(y * expected.width + x) * 4 + 2] - actual.data[src + 2]),
          Math.abs(expected.data[(y * expected.width + x) * 4 + 3] - actual.data[src + 3]),
        )
      } else {
        delta = 255
      }
      if (delta > maxChannelDelta) maxChannelDelta = delta
      if (delta > threshold) {
        differing++
        if (x < minX) minX = x
        if (y < minY) minY = y
        if (x > maxX) maxX = x
        if (y > maxY) maxY = y
        out[dst] = 255
        out[dst + 1] = 24
        out[dst + 2] = 96
        out[dst + 3] = 255
      } else {
        const luma = Math.round((baseR * 0.299 + baseG * 0.587 + baseB * 0.114) * 0.35)
        out[dst] = luma
        out[dst + 1] = luma
        out[dst + 2] = luma
        out[dst + 3] = 255
      }
    }
  }
  if (diffPath) writeFileSync(diffPath, encodePng({ width, height, data: out }))
  const totalPixels = width * height
  return {
    expectedSize: { width: expected.width, height: expected.height },
    actualSize: { width: actual.width, height: actual.height },
    sizeMatches,
    totalPixels,
    differingPixels: differing,
    diffRatio: totalPixels === 0 ? 0 : differing / totalPixels,
    diffPercent: totalPixels === 0 ? 0 : Math.round((differing / totalPixels) * 10000) / 100,
    maxChannelDelta,
    threshold,
    bbox: maxX >= 0 ? { x: minX, y: minY, width: maxX - minX + 1, height: maxY - minY + 1 } : null,
  }
}
