import gsap from "gsap"
import { ScrollTrigger } from "gsap/ScrollTrigger"
import Lenis from "lenis"
import "./styles/index.css"

gsap.registerPlugin(ScrollTrigger)

const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches
const nav = document.querySelector<HTMLElement>("[data-nav]")

const setStuck = () => {
  if (nav) nav.dataset.stuck = String(window.scrollY > 8)
}

setStuck()

let lenis: Lenis | undefined

if (reduced) {
  document.documentElement.classList.add("no-motion")
} else {
  lenis = new Lenis({ duration: 1.05, smoothWheel: true, wheelMultiplier: 1, touchMultiplier: 1.6 })
  lenis.on("scroll", ScrollTrigger.update)
  gsap.ticker.add((time) => lenis?.raf(time * 1000))
  gsap.ticker.lagSmoothing(0)

  const titleLines = gsap.utils.toArray<HTMLElement>("[data-hero-title] .mk > span")
  const heroReveals = gsap.utils.toArray<HTMLElement>("[data-reveal]").filter((el) => el.closest(".hero"))

  const intro = gsap.timeline({ defaults: { ease: "power4.out" } })

  intro.from(titleLines, { yPercent: 112, duration: 1.05, stagger: 0.075 }, 0.05)
  if (heroReveals.length) {
    intro.to(heroReveals, { opacity: 1, y: 0, duration: 0.9, stagger: 0.09, ease: "power3.out" }, 0.35)
  }

  const reveals = gsap.utils.toArray<HTMLElement>("[data-reveal]").filter((el) => !el.closest(".hero"))

  const settle = (element: HTMLElement) =>
    gsap.getProperty(element, "opacity") === 1 || element.dataset.shown === "1"

  const sweep = () => {
    const limit = window.innerHeight * 0.92
    let step = 0
    for (const element of reveals) {
      if (element.dataset.shown === "1") continue
      if (settle(element)) {
        element.dataset.shown = "1"
        continue
      }
      if (element.getBoundingClientRect().top > limit) continue
      element.dataset.shown = "1"
      gsap.to(element, {
        opacity: 1,
        y: 0,
        duration: 0.8,
        ease: "power3.out",
        delay: Math.min(step++ * 0.06, 0.36),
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
  lenis.on("scroll", requestSweep)
  window.addEventListener("resize", requestSweep)

  const rail = document.querySelector<HTMLElement>("[data-rail]")
  if (rail) {
    gsap.to(rail, {
      scaleX: 1,
      ease: "none",
      scrollTrigger: {
        trigger: ".compat__rows",
        start: "top 72%",
        end: "bottom 78%",
        scrub: 0.6,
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
      scrollTrigger: { trigger: diagram, start: "top 82%", once: true },
    })
    gsap.from(diagram.querySelectorAll(".diagram__core, .diagram__shell"), {
      y: 14,
      opacity: 0,
      duration: 0.6,
      ease: "power3.out",
      stagger: 0.08,
      scrollTrigger: { trigger: diagram, start: "top 82%", once: true },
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
      lenis?.scrollTo(target, { offset: -64 })
    })
  }

  window.addEventListener("resize", () => ScrollTrigger.refresh())
}

window.addEventListener("scroll", setStuck, { passive: true })
