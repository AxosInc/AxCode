param(
    [int]$Port = 14500,
    [string]$DataDir = "$env:LOCALAPPDATA\axcode-blood",
    [string]$Password = ""
)
$exe = Join-Path $PSScriptRoot "dist\axcode-sidecar.exe"
if (-not (Test-Path $exe)) {
    Write-Error "missing $exe - build it first (see README.md)"
    exit 1
}
$env:AXCODE_PORT = "$Port"
$env:AXCODE_DATA_DIR = $DataDir
if ($Password -ne "") { $env:AXCODE_PASSWORD = $Password }
& $exe
exit $LASTEXITCODE
