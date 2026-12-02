param(
    [string]$JavaHome = $env:JAVA_HOME,
    [string]$CompilerDirectory = (Join-Path $PSScriptRoot 'input/compiler-2.4.21')
)
$ErrorActionPreference = 'Stop'
if (-not $JavaHome) { throw 'Specify -JavaHome with a JDK 17 directory' }
$compilerLock = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'compiler-lock.json') -Raw | ConvertFrom-Json -AsHashtable
$compilerLibraries = foreach ($name in $compilerLock.Keys | Sort-Object) {
    $file = Join-Path $CompilerDirectory $name
    if (-not (Test-Path -LiteralPath $file) -or (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $compilerLock[$name]) {
        throw "Pinned compiler input missing or changed: $name"
    }
    $file
}
$build = Join-Path $PSScriptRoot 'build'
$classes = Join-Path $build 'source-core'
if (Test-Path -LiteralPath $classes) { Remove-Item -LiteralPath $classes -Recurse -Force }
[IO.Directory]::CreateDirectory($classes) | Out-Null
$libraries = @(Get-ChildItem (Join-Path $build 'lib') -Filter '*.jar' | ForEach-Object FullName)
$libraries += Join-Path $CompilerDirectory 'annotations-13.0.jar'
$sources = @(Get-ChildItem (Join-Path $PSScriptRoot 'upstream') -Recurse -File | Where-Object { $_.Extension -in '.kt', '.java' } | ForEach-Object FullName)
$sources += Join-Path $PSScriptRoot 'src/moyu/legado/Host.java'
$sources += Join-Path $PSScriptRoot 'src/moyu/legado/HttpResponse.java'
$sources += @(Get-ChildItem (Join-Path $PSScriptRoot 'src') -Recurse -Filter '*.kt' | ForEach-Object FullName)
$javaSources = @($sources | Where-Object { $_.EndsWith('.java') })
# Kotlin resolves the host from source; it is compiled into bridge.jar after core classes exist.
$sources += Join-Path $PSScriptRoot 'src/com/script/javascript/RhinoScriptEngine.java'
$classpath = $libraries -join ';'
& (Join-Path $JavaHome 'bin/java.exe') -Xmx512m -cp ($compilerLibraries -join ';') org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -no-stdlib -no-reflect -jvm-target 1.8 -classpath $classpath -d $classes @sources
if ($LASTEXITCODE -ne 0) { throw 'Legado Kotlin source compilation failed (no extracted core classes on classpath)' }
& (Join-Path $JavaHome 'bin/javac.exe') --release 8 -encoding UTF-8 -cp "$classes;$classpath" -d $classes @javaSources
if ($LASTEXITCODE -ne 0) { throw 'Legado Java source compilation failed' }
[PSCustomObject]@{ sourceFiles=$sources.Count; output=$classes; coreFromSource=$true } | ConvertTo-Json
