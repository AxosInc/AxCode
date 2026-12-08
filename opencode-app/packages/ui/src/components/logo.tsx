import { type ComponentProps } from "solid-js"

export const Mark = (props: { class?: string }) => {
  return (
    <svg
      data-component="logo-mark"
      classList={{ [props.class ?? ""]: !!props.class }}
      viewBox="0 0 16 20"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
    >
      <path data-slot="logo-logo-mark-shadow" d="M12 16H4V8H12V16Z" fill="var(--icon-weak-base)" />
      <path data-slot="logo-logo-mark-o" d="M12 4H4V16H12V4ZM16 20H0V0H16V20Z" fill="var(--icon-strong-base)" />
    </svg>
  )
}

export const Splash = (props: Pick<ComponentProps<"svg">, "ref" | "class">) => {
  return (
    <svg
      ref={props.ref}
      data-component="logo-splash"
      classList={{ [props.class ?? ""]: !!props.class }}
      viewBox="0 0 80 100"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
    >
      <path d="M60 80H20V40H60V80Z" fill="var(--icon-base)" />
      <path d="M60 20H20V80H60V20ZM80 100H0V0H80V100Z" fill="var(--icon-strong-base)" />
    </svg>
  )
}

/**
 * The inline wordmark used by the nav menus and the About page. The letterforms belong to AxCode
 * Code now, so they are set as text: one string to change, and no hand-built glyph table to keep.
 */
export const Logo = (props: { class?: string }) => {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 234 42"
      fill="none"
      role="img"
      aria-label="AxCode"
      classList={{ [props.class ?? ""]: !!props.class }}
    >
      <text
        x="0"
        y="34"
        textLength="234"
        lengthAdjust="spacingAndGlyphs"
        font-size="36"
        font-weight="700"
        letter-spacing="-1"
        fill="var(--icon-base)"
        style={{ "font-family": "var(--font-family-text, ui-sans-serif, system-ui, sans-serif)" }}
      >
        AxCode
      </text>
    </svg>
  )
}
