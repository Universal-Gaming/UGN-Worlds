param([Parameter(ValueFromRemainingArguments = $true)][string[]]$GradleArguments)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$expected = '20f1b1176237254a6fc204d8434196fa11a4cfb387567519c61556e8710aed78'
if (-not $env:LOCALAPPDATA) { throw 'LOCALAPPDATA is required for the per-user Gradle cache.' }
$cache = Join-Path $env:LOCALAPPDATA 'UGNAndroidTools\Gradle'
$archive = Join-Path $cache 'gradle-8.13-bin.zip'
$gradle = Join-Path $cache 'gradle-8.13\bin\gradle.bat'
if (-not (Test-Path -LiteralPath $gradle -PathType Leaf)) {
    New-Item -ItemType Directory -Path $cache -Force | Out-Null
    if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) {
        Invoke-WebRequest -UseBasicParsing -Uri 'https://services.gradle.org/distributions/gradle-8.13-bin.zip' -OutFile $archive -TimeoutSec 180
    }
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expected) {
        throw 'Gradle distribution checksum mismatch. The cached archive was preserved for inspection.'
    }
    Expand-Archive -LiteralPath $archive -DestinationPath $cache
}
$project = Split-Path -Parent $PSScriptRoot
& $gradle --project-dir $project @GradleArguments
exit $LASTEXITCODE
