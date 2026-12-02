$ErrorActionPreference = 'Stop'
$runtime = Join-Path $PSScriptRoot 'runtime'
$version = (& (Join-Path $runtime 'java/bin/java.exe') --version) -join "`n"
if ($LASTEXITCODE -ne 0 -or $version -notmatch 'Temurin-17\.0\.21\.1\+2') { throw 'Only the pinned Temurin runtime may enter this bundle' }
$lock = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'dependency-lock.json') -Raw | ConvertFrom-Json -AsHashtable
$libraries = @(Get-ChildItem -LiteralPath (Join-Path $runtime 'lib') -Filter '*.jar')
if ($libraries.Count -ne $lock.Count) { throw 'Unexpected runtime library count' }
foreach ($library in $libraries) {
    if (-not $lock.ContainsKey($library.Name) -or (Get-FileHash -LiteralPath $library.FullName -Algorithm SHA256).Hash -ne $lock[$library.Name]) { throw "Runtime library mismatch: $($library.Name)" }
}
$notices = Join-Path $runtime 'licenses'
[IO.Directory]::CreateDirectory($notices) | Out-Null
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'LICENSE'), (Join-Path $PSScriptRoot 'THIRD-PARTY.md') -Destination $runtime -Force
Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'licenses') -File | Copy-Item -Destination $notices -Force
foreach ($library in $libraries) {
    $zip = [IO.Compression.ZipFile]::OpenRead($library.FullName)
    try {
        foreach ($entry in $zip.Entries | Where-Object { $_.FullName -match '(?i)(license|notice|copying)' -and $_.Name }) {
            $root = [IO.Path]::GetFullPath((Join-Path $notices $library.BaseName)) + [IO.Path]::DirectorySeparatorChar
            $target = [IO.Path]::GetFullPath((Join-Path $root $entry.FullName))
            if (-not $target.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) { throw 'Unsafe notice archive path' }
            [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target)) | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $target, $true)
        }
    } finally { $zip.Dispose() }
}
$rhino = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'runtime-lock.json') -Raw | ConvertFrom-Json
$rhinoSource = Join-Path $PSScriptRoot "input/$($rhino.rhinoSource.file)"
if ((Get-FileHash -LiteralPath $rhinoSource -Algorithm SHA256).Hash -ne $rhino.rhinoSource.sha256) { throw 'Rhino corresponding source mismatch' }
Copy-Item -LiteralPath $rhinoSource -Destination $runtime -Force
# Only core source/build inputs; never archive the repository/profile or a whole input directory.
$sourceZip = Join-Path $runtime 'corresponding-core-source.zip'
if (Test-Path -LiteralPath $sourceZip) { Remove-Item -LiteralPath $sourceZip -Force }
$zip = [IO.Compression.ZipFile]::Open($sourceZip, [IO.Compression.ZipArchiveMode]::Create)
try {
    $files = @(Get-ChildItem -LiteralPath $PSScriptRoot -File | Where-Object { $_.Extension -in '.ps1', '.json', '.md', '.rs' -or $_.Name -eq 'LICENSE' })
    foreach ($folder in @('upstream', 'src', 'tests', 'licenses')) { $files += Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot $folder) -File -Recurse }
    foreach ($file in $files) {
        $name = [IO.Path]::GetRelativePath($PSScriptRoot, $file.FullName).Replace('\', '/')
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $file.FullName, $name) | Out-Null
    }
    foreach ($library in $libraries) { [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $library.FullName, "lib/$($library.Name)") | Out-Null }
} finally { $zip.Dispose() }
[PSCustomObject]@{runtime=$runtime; java='Temurin-17.0.21.1+2'; dependencies=$lock; core=(Get-FileHash (Join-Path $runtime 'core.jar')).Hash; bridge=(Get-FileHash (Join-Path $runtime 'bridge.jar')).Hash; source=(Get-FileHash $sourceZip).Hash} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $runtime 'build-receipt.json') -Encoding utf8NoBOM
Write-Output 'PASS bundle inputs: pinned runtime/dependencies, original notices, core/Rhino corresponding sources; not a public-release license approval'
