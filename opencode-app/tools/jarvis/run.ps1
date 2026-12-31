param(
  [Parameter(ValueFromRemainingArguments = $true)]
  [string[]]$JarvisArgs
)

Push-Location $PSScriptRoot
try {
  & bun run main.mjs @JarvisArgs
} finally {
  Pop-Location
}
