$ErrorActionPreference = 'Stop'
$inputRoot = Join-Path $PSScriptRoot 'input'
$compiler = Join-Path $inputRoot 'compiler-2.4.21'
[IO.Directory]::CreateDirectory($compiler) | Out-Null
$lock = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'compiler-lock.json') -Raw | ConvertFrom-Json -AsHashtable
$downloads = foreach ($name in $lock.Keys) {
    $coordinate = switch ($name) {
        'annotations-13.0.jar' { 'org/jetbrains/annotations/13.0' }
        'kotlinx-coroutines-core-jvm-1.9.0.jar' { 'org/jetbrains/kotlinx/kotlinx-coroutines-core-jvm/1.9.0' }
        'trove4j-1.0.20200330.jar' { 'org/jetbrains/intellij/deps/trove4j/1.0.20200330' }
        default {
            if ($name -notmatch '^(kotlin-[a-z-]+)-2\.4\.21\.jar$') { throw "Unknown compiler input $name" }
            "org/jetbrains/kotlin/$($Matches[1])/2.4.21"
        }
    }
    @{path=(Join-Path $compiler $name);url="https://repo.maven.apache.org/maven2/$coordinate/$name";hash=$lock[$name]}
}
$runtime = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'runtime-lock.json') -Raw | ConvertFrom-Json
$downloads += @($runtime.rhino, $runtime.rhinoSource) | ForEach-Object { @{path=(Join-Path $inputRoot $_.file);url=$_.url;hash=$_.sha256} }
foreach ($item in $downloads) {
    if (-not (Test-Path -LiteralPath $item.path)) { Invoke-WebRequest -Uri $item.url -OutFile $item.path -TimeoutSec 180 }
    if ((Get-FileHash -LiteralPath $item.path -Algorithm SHA256).Hash -ne $item.hash) { throw "Pinned input changed or incomplete: $($item.path)" }
}
Write-Output 'PASS compiler and official Rhino inputs: fixed HTTPS URLs and SHA256; no application data modified'
