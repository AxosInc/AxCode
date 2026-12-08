// The "axcode" wordmark. "ax" is drawn in the same 3-unit pin grid as the rest; "code" keeps its original
// letterforms, so the strong half of the mark still starts at the "c".

/** Logo width in SVG units; the height is 42. One pin cell is 3 units. */
export const W = 180

/** Pin grid columns. */
export const COLS = 60

/** Index of the final "e", whose top counter is the lodger's hole. */
export const LAST = 5

/** The final "e"'s centre, in SVG units. */
export const E_CX = 162

// Each letter in the 180 by 42 logo viewBox, with its counter shadow, stem, and bottom-centre pivot.
export const LETTERS = [
  {
    cx: 12,
    weak: "M6 9H18V18H6ZM6 21H18V33H6Z",
    fill: "var(--icon-base)",
    stem: "M3 6H21V9H3ZM3 33H21V36H3ZM0 9H6V33H0ZM18 9H24V33H18ZM0 18H24V21H0Z",
  },
  {
    cx: 42,
    weak: "M0 0Z",
    fill: "var(--icon-base)",
    stem: "M30 6H36V12H30ZM48 6H54V12H48ZM33 12H39V18H33ZM45 12H51V18H45ZM36 18H48V24H36ZM33 24H39V30H33ZM45 24H51V30H45ZM30 30H36V36H30ZM48 30H54V36H48Z",
  },
  {
    cx: 72,
    weak: "M84 30H66V18H84V30Z",
    fill: "var(--icon-strong-base)",
    stem: "M84 12H66V30H84V36H60V6H84V12Z",
  },
  {
    cx: 102,
    weak: "M108 30H96V18H108V30Z",
    fill: "var(--icon-strong-base)",
    stem: "M108 12H96V30H108V12ZM114 36H90V6H114V36Z",
  },
  {
    cx: 132,
    weak: "M138 30H126V18H138V30Z",
    fill: "var(--icon-strong-base)",
    stem: "M138 12H126V30H138V12ZM144 36H120V6H138V0H144V36Z",
  },
  {
    cx: 162,
    weak: "M174 24V30H156V24H174Z",
    fill: "var(--icon-strong-base)",
    stem: "M156 12V18H168V12H156ZM174 24H156V30H174V36H150V6H174V24Z",
  },
] as const

// The wordmark as a 60×14 pin grid: 1 = counter shadow, 2 = light "ax", 3 = strong "code".
export const GRID = [
  "..............................................33............",
  "..............................................33............",
  ".222222...22....22..33333333..33333333..33333333..33333333..",
  "22111122..22....22..33333333..33333333..33333333..33333333..",
  "22111122...22..22...33........33....33..33....33..33....33..",
  "22111122...22..22...33........33....33..33....33..33....33..",
  "22222222....2222....33111111..33111133..33111133..33333333..",
  "22111122....2222....33111111..33111133..33111133..33333333..",
  "22111122...22..22...33111111..33111133..33111133..33111111..",
  "22111122...22..22...33111111..33111133..33111133..33111111..",
  "22111122..22....22..33333333..33333333..33333333..33333333..",
  ".222222...22....22..33333333..33333333..33333333..33333333..",
  "............................................................",
  "............................................................",
]
