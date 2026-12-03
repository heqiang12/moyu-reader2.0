# 一键构建 Windows 安装包：校验版本 → tauri build → 同步根目录启动 exe
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$packageVersion = (Get-Content package.json -Raw | ConvertFrom-Json).version
$cargoVersion = (Select-String -Path src-tauri/Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$tauriVersion = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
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
