import gsap from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import Lenis from "lenis"
import { mountBrush } from "./brush"
import "./styles/index.css"

gsap.registerPlugin(ScrollTrigger)

const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches
const nav = document.querySelector<HTMLElement>("[data-nav]")
let lenis: Lenis | undefined

const setStuck = () => {
  if (nav) nav.dataset.stuck = String(window.scrollY > 8)
}
setStuck()

const scheme = window.matchMedia("(prefers-color-scheme: dark)")
const palettes = {
  light: ["#3f4a5c", "#6c7a90", "#9aa6b8", "#cfd5de", "#ffffff"],
  dark: ["#070b14", "#12203a", "#294671", "#5f83b8", "#d7e6fb"],
} as const
let brushes: { destroy: () => void }[] = []

const mountBrushes = () => {
  for (const brush of brushes) brush.destroy()
  brushes = []
  const stops = scheme.matches ? palettes.dark : palettes.light
  const pageBrush = document.querySelector<HTMLCanvasElement>("[data-brush]")
  if (pageBrush) {
    delete pageBrush.dataset.brushState
    brushes.push(mountBrush(pageBrush, { stops, pointer: true, quality: 360, speed: 1 }))
  }
  const appBrush = document.querySelector<HTMLCanvasElement>("[data-brush-app]")
  if (appBrush) brushes.push(mountBrush(appBrush, { stops, quality: 360, speed: 0.9, time: 4, intensity: 1.05 }))
}

mountBrushes()
scheme.addEventListener("change", mountBrushes)

if (reduced) {
  document.documentElement.classList.add("no-motion")
} else {
  lenis = new Lenis({ duration: 1.05, smoothWheel: true, wheelMultiplier: 1, touchMultiplier: 1.6 })
  lenis.on("scroll", ScrollTrigger.update)
  gsap.ticker.add((time) => lenis?.raf(time * 1000))
  gsap.ticker.lagSmoothing(0)

  const titleLines = gsap.utils.toArray<HTMLElement>("[data-hero-title] .mk > span")
  const heroReveals = gsap.utils.toArray<HTMLElement>("[data-reveal]").filter((el) => el.closest(".hero"))
  const kick = document.querySelector<HTMLElement>(".hero .kick")
  const appWindow = document.querySelector<HTMLElement>("[data-app-window]")

  const intro = gsap.timeline({ defaults: { ease: "power4.out" } })
  if (kick) intro.from(kick, { opacity: 0, y: 10, duration: 0.7 }, 0)
  if (titleLines.length) intro.from(titleLines, { yPercent: 112, duration: 1.05, stagger: 0.075 }, 0.08)
  if (heroReveals.length) intro.to(heroReveals, { opacity: 1, y: 0, duration: 0.85, stagger: 0.09 }, 0.42)
  if (appWindow) {
    intro.from(appWindow, { opacity: 0, y: 44, scale: 0.985, duration: 1.25, ease: "expo.out" }, 0.5)
  }

  const reveals = gsap.utils.toArray<HTMLElement>("[data-reveal]").filter((el) => !el.closest(".hero"))

  const sweep = () => {
    const limit = window.innerHeight * 0.92
    let step = 0
    for (const element of reveals) {
      if (element.dataset.shown === "1") continue
      if (element.getBoundingClientRect().top > limit) continue
      element.dataset.shown = "1"
      gsap.to(element, {
        opacity: 1,
        y: 0,
        duration: 0.7,
        ease: "power3.out",
        delay: Math.min(step++ * 0.055, 0.3),
        overwrite: true,
      })
    }
  }

  let queued = false
  const requestSweep = () => {
    if (queued) return
    queued = true
    requestAnimationFrame(() => {
      queued = false
      sweep()
    })
  }

  sweep()
  window.addEventListener("scroll", requestSweep, { passive: true })
  window.addEventListener("resize", requestSweep)
  lenis.on("scroll", requestSweep)

  const rail = document.querySelector<HTMLElement>("[data-rail]")
  if (rail) {
    gsap.to(rail, {
      scaleX: 1,
      ease: "none",
      scrollTrigger: {
        trigger: ".compat__rows",
        start: "top 74%",
        end: "bottom 78%",
        scrub: 0.5,
      },
    })
  }

  const diagram = document.querySelector<HTMLElement>("[data-diagram]")
  if (diagram) {
    gsap.to(diagram.querySelectorAll(".diagram__wire"), {
      scaleX: 1,
      scaleY: 1,
      duration: 0.55,
      ease: "power3.inOut",
      stagger: 0.09,
      scrollTrigger: { trigger: diagram, start: "top 84%", once: true },
    })
    gsap.from(diagram.querySelectorAll(".diagram__core, .diagram__shell"), {
      y: 14,
      opacity: 0,
      duration: 0.6,
      ease: "power3.out",
      stagger: 0.08,
      scrollTrigger: { trigger: diagram, start: "top 84%", once: true },
    })
  }

  ScrollTrigger.refresh()

  for (const link of document.querySelectorAll<HTMLAnchorElement>('a[href^="#"]')) {
    link.addEventListener("click", (event) => {
      const href = link.getAttribute("href")
      if (!href || href.length < 2) return
      const target = document.querySelector<HTMLElement>(href)
      if (!target) return
      event.preventDefault()
      lenis?.scrollTo(target, { offset: -76 })
    })
  }

  window.addEventListener("resize", () => ScrollTrigger.refresh())
}

window.addEventListener("scroll", setStuck, { passive: true })
