# 墨记桌面版：Windows 编译、用户级安装、开始菜单快捷方式和 Markdown 打开方式。
#
# 用法：
#   .\install.ps1
#   .\install.ps1 -Prefix D:\Tools\Moji
param(
    [string]$Prefix = ''
)

$ErrorActionPreference = 'Stop'

if (-not $Prefix) {
    if ($env:MOJI_PREFIX) {
        $Prefix = $env:MOJI_PREFIX
    } else {
        $Prefix = Join-Path $env:LOCALAPPDATA 'Programs\Moji'
    }
}

& (Join-Path $PSScriptRoot 'build.ps1') -Release
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

$targetDir = if ($env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR
} else {
    Join-Path $PSScriptRoot 'target'
}
$source = Join-Path $targetDir 'release\notes-desktop.exe'
if (-not (Test-Path -LiteralPath $source)) {
    Write-Host "错误：未找到编译产物 $source" -ForegroundColor Red
    exit 1
}

$destDir = [System.IO.Path]::GetFullPath($Prefix)
New-Item -ItemType Directory -Force -Path $destDir | Out-Null
$dest = Join-Path $destDir 'notes-desktop.exe'
Copy-Item -LiteralPath $source -Destination $dest -Force

$licenses = Join-Path $destDir 'licenses'
New-Item -ItemType Directory -Force -Path $licenses | Out-Null
foreach ($file in @('mermaid.LICENSE', 'mathjax.LICENSE')) {
    $license = Join-Path $PSScriptRoot "assets\$file"
    if (Test-Path -LiteralPath $license) {
        Copy-Item -LiteralPath $license -Destination (Join-Path $licenses $file) -Force
    }
}

$startMenu = [Environment]::GetFolderPath('Programs')
if ($startMenu) {
    $shortcutPath = Join-Path $startMenu '墨记.lnk'
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $shortcut.TargetPath = $dest
    $shortcut.WorkingDirectory = $destDir
    $shortcut.Description = '墨记 — Markdown 笔记'
    $shortcut.Save()
}

$classes = 'HKCU:\Software\Classes'
$progId = 'Moji.Notes.Markdown'
New-Item -Path "$classes\$progId\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "$classes\$progId" -Name '(default)' -Value 'Markdown 文档'
Set-ItemProperty -Path "$classes\$progId\shell\open\command" -Name '(default)' -Value ('"' + $dest + '" "%1"')
New-Item -Path "$classes\$progId\DefaultIcon" -Force | Out-Null
Set-ItemProperty -Path "$classes\$progId\DefaultIcon" -Name '(default)' -Value ($dest + ',0')
foreach ($ext in @('.md', '.markdown', '.mdown', '.mkd')) {
    $openWith = "$classes\$ext\OpenWithProgids"
    New-Item -Path $openWith -Force | Out-Null
    New-ItemProperty -Path $openWith -Name $progId -Value '' -PropertyType String -Force | Out-Null
}

try {
    $signature = @'
[DllImport("shell32.dll")]
public static extern void SHChangeNotify(int eventId, uint flags, IntPtr item1, IntPtr item2);
'@
    $notify = Add-Type -MemberDefinition $signature -Name ShellNotify -Namespace Moji -PassThru
    $notify::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
} catch {
}

Write-Host "安装完成：$dest"
if ($startMenu) {
    Write-Host "开始菜单快捷方式：$(Join-Path $startMenu '墨记.lnk')"
}
Write-Host '已注册 Markdown（.md/.markdown/.mdown/.mkd）的“打开方式”。'
