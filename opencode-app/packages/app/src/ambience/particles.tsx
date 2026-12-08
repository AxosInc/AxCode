import { createEffect, onCleanup, onMount, type Accessor } from "solid-js"
import { FALLING_MODES, STARRY_MODES, type WeatherTuning } from "./contract"
import { cursorForce, particleCount } from "./weather"
import "./particles.css"

/** One grain of weather. Positions are CSS pixels inside the band, velocities pixels per second. */
interface Grain {
  x: number
  y: number
  vx: number
  vy: number
  r: number
  a: number
  /** Sway phase for snow, twinkle phase for stars. */
  phase: number
}

/**
 * One soft flake sprite, drawn once and scaled per grain.
 *
 * A flat `arc` at a radius under two pixels lands on a handful of device pixels and reads as a hard white square. A
 * radial gradient scaled to the grain keeps every flake round and feathered, at the cost of one `drawImage`.
 */
let flake: HTMLCanvasElement | undefined

function flakeSprite() {
  if (flake) return flake
  const size = 32
  const canvas = document.createElement("canvas")
  canvas.width = size
  canvas.height = size
  const context = canvas.getContext("2d")

  if (!context) return canvas
  const gradient = context.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2)
  gradient.addColorStop(0, "rgba(255, 255, 255, 1)")
  gradient.addColorStop(0.42, "rgba(244, 250, 255, 0.78)")
  gradient.addColorStop(1, "rgba(214, 232, 255, 0)")
  context.fillStyle = gradient
  context.fillRect(0, 0, size, size)
  flake = canvas

  return flake
}

export interface WeatherLayerProps {
  weather: Accessor<WeatherTuning>
  /** Calm Mode: the grains are drawn where they are and stop moving. */
  calm: Accessor<boolean>
  /** Wind this frame, tuning plus the typing gust. */
  wind: Accessor<number>
  /** Snow lying on the rim, in CSS pixels. */
  pile: Accessor<number>
  /** Lightning brightness, 0..1. */
  flash: Accessor<number>
  /** The pointer in client coordinates, or undefined when it is nowhere near the band. */
  caret: Accessor<{ x: number; y: number } | undefined>
}

/**
 * The falling half of the ambience: a canvas over a band anchored to the top edge of the composer. The host owns the
 * physics of the pile and the gust; this draws them, plus the grains that fall between.
 */
export function WeatherLayer(props: WeatherLayerProps) {
  let canvas: HTMLCanvasElement | undefined
  let frame = 0
  let grains: Grain[] = []
  let width = 0
  let height = 0
  let last = 0
  // The band's client origin, cached so a frame never reads layout. A scroll or a resize refreshes it.
  let originX = 0
  let originY = 0

  const place = () => {
    if (!canvas) return
    const box = canvas.getBoundingClientRect()
    originX = box.left
    originY = box.top
  }

  const resize = () => {
    if (!canvas) return
    const box = canvas.getBoundingClientRect()
    width = Math.max(0, Math.round(box.width))
    height = Math.max(0, Math.round(box.height))
    originX = box.left
    originY = box.top
    const ratio = window.devicePixelRatio || 1
    canvas.width = Math.round(width * ratio)
    canvas.height = Math.round(height * ratio)
    const context = canvas.getContext("2d")
    context?.setTransform(ratio, 0, 0, ratio, 0, 0)
    grains = seed(props.weather(), width, height, grains)
  }

  const paint = (now: number) => {
    frame = requestAnimationFrame(paint)

    if (!canvas) return
    const context = canvas.getContext("2d")

    if (!context || width === 0 || height === 0) return

    const tuning = props.weather()
    const calm = props.calm()
    const dt = calm || last === 0 ? 0 : Math.min(0.1, (now - last) / 1000)
    last = now

    if (!calm && grains.length !== particleCount(tuning, width, height)) grains = seed(tuning, width, height, grains)

    // The pointer arrives in client coordinates so the caller never has to know where the band is; the canvas does.
    const pointer = props.caret()
    let caret: { x: number; y: number } | undefined

    if (pointer) {
      const x = pointer.x - originX
      const y = pointer.y - originY

      // A pointer this far outside the band has no ways to push it, so the grains are left alone.
      if (y > -60 && y < height + 60 && x > -60 && x < width + 60) caret = { x, y }
    }

    step(tuning, grains, dt, props.wind(), width, height, caret)

    context.clearRect(0, 0, width, height)
    context.globalAlpha = 1
    draw(tuning, grains, context, width, height, now)
    drawPile(props.pile(), context, width, height)

    const flash = props.flash()

    if (flash > 0.01) {
      context.fillStyle = `rgba(214, 232, 255, ${Math.min(0.35, flash * 0.3)})`
      context.fillRect(0, 0, width, height)
    }
  }

  onMount(() => {
    resize()
    const observer = typeof ResizeObserver === "undefined" ? undefined : new ResizeObserver(() => resize())

    if (canvas && observer) observer.observe(canvas)
    const preference = window.matchMedia("(prefers-reduced-motion: reduce)")
    const rerun = () => resize()
    preference.addEventListener("change", rerun)
    // Scrolling moves the composer without resizing anything, so the cached origin is followed the cheap way.
    window.addEventListener("scroll", place, { capture: true, passive: true })
    window.addEventListener("resize", place, { passive: true })
    frame = requestAnimationFrame(paint)

    onCleanup(() => {
      cancelAnimationFrame(frame)
      observer?.disconnect()
      preference.removeEventListener("change", rerun)
      window.removeEventListener("scroll", place, { capture: true } as EventListenerOptions)
      window.removeEventListener("resize", place)
    })
  })

  // A preset or a slider change re-seeds at the new size and density instead of waiting for the next frame's check.
  createEffect(() => {
    props.weather()
    resize()
  })

  return <canvas ref={canvas} class="ambience-particles" aria-hidden="true" />
}

function seed(tuning: WeatherTuning, width: number, height: number, previous: readonly Grain[]): Grain[] {
  const count = particleCount(tuning, width, height)

  if (count === 0 || width === 0 || height === 0) return []

  return Array.from({ length: count }, (_, index) => {
    const kept = previous[index]

    return kept ?? fresh(tuning, width, height)
  })
}

function fresh(tuning: WeatherTuning, width: number, height: number): Grain {
  const rain = tuning.mode === "rain" || tuning.mode === "drizzle" || tuning.mode === "storm"

  return {
    x: Math.random() * width,
    y: Math.random() * height,
    vx: 0,
    vy: rain ? tuning.speed : tuning.speed * (0.5 + Math.random() * 0.8),
    r: Math.max(0.35, tuning.size * (rain ? 0.6 : 0.35 + Math.random() * 0.55)),
    a: 0.35 + Math.random() * 0.65,
    phase: Math.random() * Math.PI * 2,
  }
}

function step(
  tuning: WeatherTuning,
  grains: Grain[],
  dt: number,
  wind: number,
  width: number,
  height: number,
  caret: { x: number; y: number } | undefined,
) {
  if (dt <= 0) return
  const rain = tuning.mode === "rain" || tuning.mode === "drizzle" || tuning.mode === "storm"

  for (const grain of grains) {
    grain.phase += dt
    const sway = rain ? 0 : Math.sin(grain.phase * 1.6) * tuning.size * 4
    grain.vx = wind + sway
    grain.x += grain.vx * dt
    grain.y += grain.vy * dt

    if (caret) {
      const force = cursorForce(tuning, grain, caret, dt)
      grain.x += force.x
      grain.y += force.y
    }

    if (grain.y > height + grain.r) {
      grain.y = -grain.r
      grain.x = Math.random() * Math.max(1, width)
    }

    if (grain.x < -8) grain.x = width + 8

    if (grain.x > width + 8) grain.x = -8
  }
}

function draw(
  tuning: WeatherTuning,
  grains: readonly Grain[],
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
  now: number,
) {
  const stars = STARRY_MODES.has(tuning.mode)
  const falling = FALLING_MODES.has(tuning.mode)
  const rain = tuning.mode === "rain" || tuning.mode === "drizzle" || tuning.mode === "storm"

  if (tuning.mode === "fog") {
    context.fillStyle = "rgba(190, 205, 225, 0.06)"
    context.fillRect(0, 0, width, height)

    return
  }

  if (stars) {
    const sprite = flakeSprite()

    for (const grain of grains) {
      const twinkle = 0.55 + 0.45 * Math.sin(now / 900 + grain.phase)
      const x = ((grain.x % width) + width) % width
      const radius = Math.max(0.6, grain.r * 0.9)
      context.globalAlpha = grain.a * twinkle
      context.drawImage(sprite, x - radius * 2, (grain.y % height) - radius * 2, radius * 4, radius * 4)
    }

    context.globalAlpha = 1
  }

  if (!falling) return

  const sprite = rain ? undefined : flakeSprite()

  for (const grain of grains) {
    const x = ((grain.x % width) + width) % width

    if (!sprite) {
      context.strokeStyle = `rgba(186, 210, 240, ${grain.a * 0.8})`
      context.lineWidth = Math.max(0.6, grain.r * 0.5)
      context.beginPath()
      context.moveTo(x, grain.y)
      context.lineTo(x - grain.vx * 0.05, grain.y - Math.max(6, grain.r * 4))
      context.stroke()
      continue
    }

    // A flake falls into a headwind, so it stretches along its own path instead of staying a perfect disc.
    const stretch = 1 + Math.min(0.55, Math.abs(grain.vy) / 260)
    const reach = grain.r * 1.5
    context.globalAlpha = grain.a
    context.drawImage(sprite, x - reach, grain.y - reach * stretch, reach * 2, reach * 2 * stretch)
  }

  context.globalAlpha = 1
}

/**
 * Snow lying on the top rim: one soft drift that thins to nothing at both ends.
 *
 * The top edge is two summed sines plus a slow wobble, so the drift reads as snow that settled unevenly, and the
 * envelope takes its depth to zero at the ends — otherwise the canvas edge cuts the snow into a bright rectangle. The
 * fill fades upward and the crest is a single soft line, so at a few pixels deep it reads as settled snow, not a bar.
 */
function drawPile(pile: number, context: CanvasRenderingContext2D, width: number, height: number) {
  if (pile <= 0.4 || width === 0) return

  const depth = Math.min(pile, height)
  const columns = Math.max(12, Math.min(200, Math.round(width / 4)))
  const span = width / Math.max(1, columns - 1)
  const envelope = (t: number) => Math.max(0, Math.min(1, t * 7, (1 - t) * 7))
  const surface = (index: number) => {
    const t = index / columns
    const wave = Math.sin(t * 9.4 + 0.8) * 0.42 + Math.sin(t * 23.7 + 2.1) * 0.2 + Math.sin(t * 3.1) * 0.24

    return height - depth * envelope(t) * (0.55 + wave * 0.35)
  }

  const gradient = context.createLinearGradient(0, height - depth, 0, height)
  gradient.addColorStop(0, "rgba(248, 252, 255, 0.3)")
  gradient.addColorStop(0.55, "rgba(250, 253, 255, 0.62)")
  gradient.addColorStop(1, "rgba(255, 255, 255, 0.82)")

  context.fillStyle = gradient
  context.beginPath()
  context.moveTo(-span, height)

  for (let index = 0; index <= columns; index += 1) context.lineTo(index * span, surface(index))

  context.lineTo(width + span, height)
  context.closePath()
  context.fill()

  // A single soft line along the crest is what makes the drift catch the light rather than read as a mask.
  context.strokeStyle = "rgba(255, 255, 255, 0.5)"
  context.lineWidth = 0.8
  context.beginPath()
  context.moveTo(0, surface(0))

  for (let index = 1; index <= columns; index += 1) context.lineTo(index * span, surface(index))

  context.stroke()
}
