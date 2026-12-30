import { deflateSync, inflateSync } from "node:zlib"

const SIGNATURE = Uint8Array.from([137, 80, 78, 71, 13, 10, 26, 10])

function crc32(bytes) {
  let crc = 0xffffffff
  for (let i = 0; i < bytes.length; i++) {
    crc ^= bytes[i]
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1))
  }
  return (crc ^ 0xffffffff) >>> 0
}

function paeth(a, b, c) {
  const p = a + b - c
  const pa = Math.abs(p - a)
  const pb = Math.abs(p - b)
  const pc = Math.abs(p - c)
  if (pa <= pb && pa <= pc) return a
  if (pb <= pc) return b
  return c
}

export function decodePng(input) {
  const bytes = input instanceof Uint8Array ? input : new Uint8Array(input)
  for (let i = 0; i < SIGNATURE.length; i++) {
    if (bytes[i] !== SIGNATURE[i]) throw new Error("not a PNG file")
  }
  let offset = 8
  let width = 0
  let height = 0
  let bitDepth = 0
  let colorType = 0
  let interlace = 0
  let palette = null
  let trns = null
  const idat = []
  while (offset < bytes.length) {
    const length = (bytes[offset] << 24) | (bytes[offset + 1] << 16) | (bytes[offset + 2] << 8) | bytes[offset + 3]
    const type = String.fromCharCode(bytes[offset + 4], bytes[offset + 5], bytes[offset + 6], bytes[offset + 7])
    const data = bytes.subarray(offset + 8, offset + 8 + length)
    offset += 12 + length
    if (type === "IHDR") {
      width = (data[0] << 24) | (data[1] << 16) | (data[2] << 8) | data[3]
      height = (data[4] << 24) | (data[5] << 16) | (data[6] << 8) | data[7]
      bitDepth = data[8]
      colorType = data[9]
      interlace = data[12]
    } else if (type === "PLTE") palette = data
    else if (type === "tRNS") trns = data
    else if (type === "IDAT") idat.push(data)
    else if (type === "IEND") break
  }
  if (interlace !== 0) throw new Error("interlaced PNG is not supported")
  if (bitDepth !== 8) throw new Error("unsupported PNG bit depth " + bitDepth)
  const channels = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 }[colorType]
  if (!channels) throw new Error("unsupported PNG color type " + colorType)
  const raw = inflateSync(Buffer.concat(idat))
  const stride = width * channels
  const pixels = new Uint8Array(stride * height)
  let pos = 0
  for (let y = 0; y < height; y++) {
    const filter = raw[pos++]
    const row = raw.subarray(pos, pos + stride)
    pos += stride
    const out = y * stride
    for (let x = 0; x < stride; x++) {
      const left = x >= channels ? pixels[out + x - channels] : 0
      const up = y > 0 ? pixels[out - stride + x] : 0
      const upLeft = y > 0 && x >= channels ? pixels[out - stride + x - channels] : 0
      let value = row[x]
      if (filter === 1) value += left
      else if (filter === 2) value += up
      else if (filter === 3) value += (left + up) >> 1
      else if (filter === 4) value += paeth(left, up, upLeft)
      pixels[out + x] = value & 0xff
    }
  }
  const rgba = new Uint8Array(width * height * 4)
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const src = (y * width + x) * channels
      const dst = (y * width + x) * 4
      if (colorType === 6) {
        rgba[dst] = pixels[src]
        rgba[dst + 1] = pixels[src + 1]
        rgba[dst + 2] = pixels[src + 2]
        rgba[dst + 3] = pixels[src + 3]
      } else if (colorType === 2) {
        rgba[dst] = pixels[src]
        rgba[dst + 1] = pixels[src + 1]
        rgba[dst + 2] = pixels[src + 2]
        rgba[dst + 3] = 255
      } else if (colorType === 0) {
        rgba[dst] = rgba[dst + 1] = rgba[dst + 2] = pixels[src]
        rgba[dst + 3] = 255
      } else if (colorType === 4) {
        rgba[dst] = rgba[dst + 1] = rgba[dst + 2] = pixels[src]
        rgba[dst + 3] = pixels[src + 1]
      } else if (colorType === 3) {
        const index = pixels[src] * 3
        rgba[dst] = palette[index]
        rgba[dst + 1] = palette[index + 1]
        rgba[dst + 2] = palette[index + 2]
        rgba[dst + 3] = trns && pixels[src] < trns.length ? trns[pixels[src]] : 255
      }
    }
  }
  return { width, height, data: rgba }
}

function chunk(type, data) {
  const out = new Uint8Array(12 + data.length)
  const length = data.length
  out[0] = (length >>> 24) & 0xff
  out[1] = (length >>> 16) & 0xff
  out[2] = (length >>> 8) & 0xff
  out[3] = length & 0xff
  out[4] = type.charCodeAt(0)
  out[5] = type.charCodeAt(1)
  out[6] = type.charCodeAt(2)
  out[7] = type.charCodeAt(3)
  out.set(data, 8)
  const crc = crc32(out.subarray(4, 8 + length))
  out[8 + length] = (crc >>> 24) & 0xff
  out[9 + length] = (crc >>> 16) & 0xff
  out[10 + length] = (crc >>> 8) & 0xff
  out[11 + length] = crc & 0xff
  return out
}

export function encodePng({ width, height, data }) {
  const stride = width * 4
  const raw = new Uint8Array((stride + 1) * height)
  for (let y = 0; y < height; y++) {
    raw[y * (stride + 1)] = 0
    raw.set(data.subarray(y * stride, (y + 1) * stride), y * (stride + 1) + 1)
  }
  const ihdr = new Uint8Array(13)
  ihdr[0] = (width >>> 24) & 0xff
  ihdr[1] = (width >>> 16) & 0xff
  ihdr[2] = (width >>> 8) & 0xff
  ihdr[3] = width & 0xff
  ihdr[4] = (height >>> 24) & 0xff
  ihdr[5] = (height >>> 16) & 0xff
  ihdr[6] = (height >>> 8) & 0xff
  ihdr[7] = height & 0xff
  ihdr[8] = 8
  ihdr[9] = 6
  const parts = [SIGNATURE, chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw)), chunk("IEND", new Uint8Array())]
  const total = parts.reduce((sum, part) => sum + part.length, 0)
  const out = new Uint8Array(total)
  let offset = 0
  for (const part of parts) {
    out.set(part, offset)
    offset += part.length
  }
  return out
}
