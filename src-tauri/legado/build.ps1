param(
    [string]$BackendJar = (Join-Path $PSScriptRoot 'input/reader-backend-2.5.4.jar'),
    [string]$JavaHome = $env:JAVA_HOME,
    [switch]$PrepareRuntime
)
$ErrorActionPreference = 'Stop'
if (-not $JavaHome) { throw 'Specify -JavaHome with a JDK 17 directory' }
$javac = Join-Path $JavaHome 'bin/javac.exe'
if (-not (Test-Path -LiteralPath $javac)) { throw 'JDK javac.exe is missing' }
$compilerVersion = & $javac --version
if ($LASTEXITCODE -ne 0 -or $compilerVersion -notmatch '^javac 17\.') { throw 'This staging core requires JDK 17' }
if ((Test-Path -LiteralPath $BackendJar) -and (Get-FileHash -LiteralPath $BackendJar -Algorithm SHA256).Hash -ne '6E434ADB9263321CCAD8A74388F054DBF24CE3BD84788AF334EC9FEA4BFC5BBF') {
    throw 'Core artifact differs from the reviewed reader-backend-2.5.4.jar; do not silently upgrade it'
}
$build = Join-Path $PSScriptRoot 'build'
$classes = Join-Path $build 'source-core'
$lib = Join-Path $build 'lib'
$overlay = Join-Path $build 'overlay'
$tests = Join-Path $build 'tests'
$dependencyLock = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'dependency-lock.json') -Raw | ConvertFrom-Json -AsHashtable
if (-not (Test-Path -LiteralPath $BackendJar) -and -not (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'lib'))) { throw 'Provide the frozen backend JAR or unpack the corresponding source bundle with its lib directory' }
foreach ($directory in @($classes, $lib, $overlay, $tests)) { [IO.Directory]::CreateDirectory($directory) | Out-Null }
foreach ($directory in @($lib, $overlay, $tests)) {
    Get-ChildItem -LiteralPath $directory | Remove-Item -Recurse -Force
}
if (Test-Path -LiteralPath $BackendJar) {
$archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $BackendJar))
try {
    foreach ($entry in $archive.Entries) {
        $destination = $null
        if ($entry.FullName -match '^BOOT-INF/lib/(kotlin-[^/]*|kotlinx-[^/]*|jsoup-[^/]*|JsoupXpath-[^/]*|json-path-[^/]*|json-smart-[^/]*|accessors-smart-[^/]*|asm-[^/]*|slf4j-api-[^/]*|rhino-[^/]*|gson-[^/]*|hutool-[^/]*|okhttp-[^/]*|okio-[^/]*|logging-interceptor-[^/]*|retrofit-\d[^/]*|commons-lang3-[^/]*|antlr4-runtime-[^/]*|xmlpull-[^/]*|kotlin-logging-[^/]*|jackson-annotations-[^/]*)\.jar$') {
            if ($entry.Name -notmatch '^(kotlin-(stdlib|reflect)|rhino-)') { $destination = Join-Path $lib $entry.Name }
        }
        if ($destination) {
            [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($destination)) | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $destination, $true)
        }
    }
} finally { $archive.Dispose() }
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'input/compiler-2.4.21/kotlin-stdlib-2.4.21.jar') -Destination $lib
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'input/rhino-1.9.2.jar') -Destination $lib
} else {
    foreach ($name in $dependencyLock.Keys) { Copy-Item -LiteralPath (Join-Path $PSScriptRoot "lib/$name") -Destination $lib }
}
foreach ($name in $dependencyLock.Keys) {
    if ((Get-FileHash -LiteralPath (Join-Path $lib $name) -Algorithm SHA256).Hash -ne $dependencyLock[$name]) { throw "Pinned runtime dependency changed: $name" }
}
if (@(Get-ChildItem -LiteralPath $lib -Filter '*.jar').Count -ne $dependencyLock.Count) { throw 'Unexpected runtime dependency count' }
& (Join-Path $PSScriptRoot 'compile-core.ps1') -JavaHome $JavaHome
if ($LASTEXITCODE -ne 0) { throw 'Legado source-core build failed' }
$classpath = "$overlay;$classes;$lib/*"
$sources = @(Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'src') -Filter '*.java' -Recurse | Where-Object { $_.Name -notin 'Host.java', 'HttpResponse.java' } | ForEach-Object FullName)
& $javac --release 17 -encoding UTF-8 -cp "$classes;$lib/*" -d $overlay @sources
if ($LASTEXITCODE -ne 0) { throw 'Legado bridge compilation failed' }
$testSources = @(Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'tests') -Filter '*.java' -Recurse | ForEach-Object FullName)
& $javac --release 17 -encoding UTF-8 -cp $classpath -d $tests @testSources
if ($LASTEXITCODE -ne 0) { throw 'Legado self-test compilation failed' }
$runtime = Join-Path $PSScriptRoot 'runtime'
if ($PrepareRuntime) {
    $release = Get-Content -LiteralPath (Join-Path $JavaHome 'release') -Raw
    if ($release -notmatch 'JAVA_VERSION="17\.0\.21\.1"' -or $release -notmatch 'IMPLEMENTOR="Eclipse Adoptium"') { throw 'Bundle preparation requires the pinned Temurin 17.0.21.1+2 JDK' }
    [IO.Directory]::CreateDirectory($runtime) | Out-Null
    $runtimeJava = Join-Path $runtime 'java'
    if (Test-Path -LiteralPath $runtimeJava) {
        $existing = (& (Join-Path $runtimeJava 'bin/java.exe') --version) -join "`n"
        $validVersion = $LASTEXITCODE -eq 0 -and $existing -match 'Temurin-17\.0\.21\.1\+2'
        $modules = & (Join-Path $runtimeJava 'bin/java.exe') --list-modules
        if (-not $validVersion -or $LASTEXITCODE -ne 0 -or -not ($modules -match '^java\.management@')) {
            Remove-Item -LiteralPath $runtimeJava -Recurse -Force
        }
    }
    if (-not (Test-Path -LiteralPath $runtimeJava)) {
        & (Join-Path $JavaHome 'bin/jlink.exe') --add-modules java.base,java.desktop,java.logging,java.management,java.naming,java.sql,java.scripting,java.xml,jdk.charsets,jdk.crypto.ec,jdk.unsupported --strip-debug --no-header-files --no-man-pages --compress=2 --output $runtimeJava
        if ($LASTEXITCODE -ne 0) { throw 'Jlink runtime preparation failed' }
    }
    Copy-Item -LiteralPath (Join-Path $JavaHome 'release') -Destination (Join-Path $runtimeJava 'input-jdk-release') -Force
    $jarTool = Join-Path $JavaHome 'bin/jar.exe'
    & $jarTool --create --file (Join-Path $runtime 'bridge.jar') --date=2026-11-25T00:00:00Z -C $overlay .
    if ($LASTEXITCODE -ne 0) { throw 'Bridge JAR creation failed' }
    & $jarTool --create --file (Join-Path $runtime 'core.jar') --date=2026-11-25T00:00:00Z -C $classes .
    if ($LASTEXITCODE -ne 0) { throw 'Core JAR creation failed' }
    [IO.Directory]::CreateDirectory((Join-Path $runtime 'lib')) | Out-Null
    Get-ChildItem -LiteralPath (Join-Path $runtime 'lib') -Filter '*.jar' | Remove-Item -Force
    foreach ($library in Get-ChildItem -LiteralPath $lib -Filter '*.jar') { Copy-Item -LiteralPath $library.FullName -Destination (Join-Path $runtime 'lib') -Force }
    & (Join-Path $PSScriptRoot 'prepare-bundle.ps1')
}
[PSCustomObject]@{ classpath=$classpath; testClasspath="$tests;$classpath"; libraryCount=@(Get-ChildItem -LiteralPath $lib -Filter '*.jar').Count; runtime=$runtime; runtimePrepared=[bool]$PrepareRuntime } | ConvertTo-Json
