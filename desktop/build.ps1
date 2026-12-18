# 墨记桌面版：Windows 一键编译。
#
# 用法：
#   .\build.ps1                  # debug 编译（保留控制台日志）
#   .\build.ps1 -Release         # release 编译（启动时不显示控制台窗口）
#   .\build.ps1 -Release -Run    # 编译后直接运行
param(
    [switch]$Release,
    [switch]$Run
)

$ErrorActionPreference = 'Stop'

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host '错误：未找到 cargo，请先安装 Rust 工具链。' -ForegroundColor Red
    exit 1
}

if ($args -contains '--release') {
    $Release = $true
}

$cargoCommand = @('build', '--manifest-path', (Join-Path $PSScriptRoot 'Cargo.toml'), '--locked')
if ($Release) {
    $cargoCommand += '--release'
}
if ($args) {
    $cargoCommand += $args
}

$targetDir = if ($env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR
} else {
    Join-Path $PSScriptRoot 'target'
}
$profileDir = if ($Release) { 'release' } else { 'debug' }
$bin = Join-Path $targetDir "$profileDir\notes-desktop.exe"

Write-Host "==> cargo $($cargoCommand -join ' ')"
& cargo @cargoCommand
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

Write-Host ''
Write-Host "✅ 编译完成：$bin"
if (Test-Path -LiteralPath $bin) {
    $size = (Get-Item -LiteralPath $bin).Length / 1MB
    Write-Host ("   大小: {0:N1} MB" -f $size)
}

if ($Run) {
    & $bin
}
