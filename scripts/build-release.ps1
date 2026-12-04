# 一键构建 Windows 安装包：校验版本 → tauri build → 同步根目录启动 exe
# 用 .NET 读文件，避免 Windows PowerShell 5.1 按 ANSI 解码 UTF-8 内容。
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch {}
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$packageVersion = ([System.IO.File]::ReadAllText((Join-Path $root 'package.json')) | ConvertFrom-Json).version
$cargoVersion = [regex]::Match([System.IO.File]::ReadAllText((Join-Path $root 'src-tauri/Cargo.toml')), '(?m)^version = "(.+)"').Groups[1].Value
$tauriVersion = ([System.IO.File]::ReadAllText((Join-Path $root 'src-tauri/tauri.conf.json')) | ConvertFrom-Json).version
if ($packageVersion -ne $cargoVersion -or $packageVersion -ne $tauriVersion) {
    throw "版本号不一致：package.json=$packageVersion Cargo.toml=$cargoVersion tauri.conf.json=$tauriVersion"
}

Write-Host "构建 MoyuReader2 $packageVersion ..."
$env:CARGO_HTTP_CHECK_REVOKE = 'false'
& npm.cmd run tauri -- build
if ($LASTEXITCODE -ne 0) { throw "构建失败，退出码 $LASTEXITCODE" }

$launcher = Join-Path $root '摸鱼阅读2.0.exe'
Copy-Item 'src-tauri/target/release/moyu-reader-v2.exe' $launcher -Force
Write-Host "已同步启动 exe：$launcher"

$installer = Get-ChildItem 'src-tauri/target/release/bundle/nsis/*.exe' |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
Write-Host "安装包：$($installer.FullName)"
