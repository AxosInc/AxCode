import { createUniqueId, type ComponentProps } from "solid-js"

/**
 * The AxCode wordmark. It used to be a hand-drawn SVG of the upstream letterforms; it is drawn
 * as text now so the brand can change with a single constant and still fill the same 720x129 box the
 * splash, the connect screen and the About page lay out against.
 */
const WORDMARK = "AxCode"

export function Wordmark(
  props: Pick<ComponentProps<"svg">, "class"> & { fade?: boolean; muted?: boolean; outline?: boolean },
) {
  const fadeId = createUniqueId()
  const gradientId = createUniqueId()

  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 720 129"
      role="img"
      aria-label="AxCode"
      fill="none"
      classList={{
        [props.class ?? ""]: !!props.class,
        "overflow-visible": true,
      }}
    >
      <g opacity={props.muted === false ? 1 : 0.6} class="[[data-color-scheme=dark]_&]:opacity-100">
        <g mask={props.fade === false ? undefined : `url(#${fadeId})`}>
          <text
            data-wordmark-text
            x="0"
            y="104"
            textLength="720"
            lengthAdjust="spacingAndGlyphs"
            font-size="118"
            font-weight="700"
            letter-spacing="-2"
            fill={props.outline ? "none" : "currentColor"}
            stroke={props.outline ? "currentColor" : undefined}
            stroke-width={props.outline ? 2 : undefined}
            style={{
              "font-family": "var(--font-family-text, ui-sans-serif, system-ui, sans-serif)",
            }}
          >
            {WORDMARK}
          </text>
        </g>
      </g>
      <defs>
        <mask id={fadeId} style="mask-type:alpha" maskUnits="userSpaceOnUse" x="0" y="0" width="720" height="129">
          <rect width="720" height="129" fill={`url(#${gradientId})`} />
        </mask>
        <linearGradient id={gradientId} x1="360" y1="68" x2="360" y2="129" gradientUnits="userSpaceOnUse">
          <stop stop-color="white" stop-opacity="0.7" />
          <stop offset="1" stop-color="white" stop-opacity="0" />
        </linearGradient>
      </defs>
    </svg>
  )
}
