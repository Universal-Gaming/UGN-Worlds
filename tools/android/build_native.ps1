param(
    [ValidateSet('arm64-v8a', 'x86_64')]
    [string]$Abi = 'arm64-v8a',
    [ValidateSet('check', 'build')]
    [string]$Operation = 'build',
    [Alias('Profile')]
    [ValidateSet('fast', 'release')]
    [string]$BuildProfile = 'fast',
    [string]$SdkRoot,
    [string]$TargetDirectory,
    [switch]$QaFastIteration,
    [switch]$Offline
)

$ErrorActionPreference = 'Stop'
if ($QaFastIteration -and ($Abi -ne 'x86_64' -or $BuildProfile -ne 'fast')) {
    throw 'QaFastIteration is only for the private x86_64 fast-profile QA library'
}
$TaskRepoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
if (-not $SdkRoot) {
    $SdkRoot = $env:ANDROID_SDK_ROOT
    if (-not $SdkRoot) { $SdkRoot = $env:ANDROID_HOME }
    if (-not $SdkRoot) { $SdkRoot = Join-Path $env:LOCALAPPDATA 'UGNAndroidSDK' }
}
if (-not $TargetDirectory) {
    $TargetDirectory = $env:CARGO_TARGET_DIR
    if (-not $TargetDirectory) { $TargetDirectory = Join-Path $TaskRepoRoot '.local\android-target' }
}
$TaskTriple = if ($Abi -eq 'arm64-v8a') { 'aarch64-linux-android' } else { 'x86_64-linux-android' }
$TaskToolchain = Join-Path $SdkRoot 'ndk\28.2.13676358\toolchains\llvm\prebuilt\windows-x86_64\bin'
$TaskCompiler = Join-Path $TaskToolchain ($TaskTriple + '26-clang.cmd')
$TaskArchiver = Join-Path $TaskToolchain 'llvm-ar.exe'
foreach ($TaskRequired in @($TaskCompiler, $TaskArchiver)) {
    if (-not (Test-Path -LiteralPath $TaskRequired -PathType Leaf)) {
        throw "Missing pinned Android NDK r28c tool: $TaskRequired"
    }
}
$TaskVersion = (Get-Content -LiteralPath (Join-Path $TaskRepoRoot 'packaging\ugn-worlds-version.txt') -Raw).Trim()
$TaskTargetKey = $TaskTriple.Replace('-', '_')
$TaskEnvironment = @{
    'CARGO_TARGET_DIR' = [IO.Path]::GetFullPath($TargetDirectory)
    'CARGO_BUILD_JOBS' = '1'
    'CARGO_INCREMENTAL' = '0'
    'RUSTFLAGS' = '-Zthreads=1 -C link-arg=-Wl,-z,max-page-size=16384'
    'CARGO_PROFILE_FAST_DEBUG' = '0'
    'CARGO_PROFILE_FAST_OPT_LEVEL' = $(if ($QaFastIteration) { '0' } else { '1' })
    'CARGO_PROFILE_FAST_LTO' = 'false'
    'CARGO_PROFILE_FAST_CODEGEN_UNITS' = '16'
}
$TaskEnvironment['CC_' + $TaskTargetKey] = $TaskCompiler
$TaskEnvironment['AR_' + $TaskTargetKey] = $TaskArchiver
$TaskEnvironment['CARGO_TARGET_' + $TaskTargetKey.ToUpperInvariant() + '_LINKER'] = $TaskCompiler
$TaskPrevious = @{}
foreach ($TaskName in $TaskEnvironment.Keys) {
    $TaskPrevious[$TaskName] = [Environment]::GetEnvironmentVariable($TaskName, 'Process')
    [Environment]::SetEnvironmentVariable($TaskName, $TaskEnvironment[$TaskName], 'Process')
}
Push-Location -LiteralPath $TaskRepoRoot
try {
    Write-Host "UGN Worlds $TaskVersion Android $Abi $Operation (API 26, NDK r28c, 16-KiB pages)"
    if ($QaFastIteration) { Write-Host 'Private QA iteration: opt-level 0; public ARM64 builds keep opt-level 1' }
    $TaskCargoArgs = @($Operation, '--package', 'ugn-worlds-android', '--target', $TaskTriple, '--profile', $BuildProfile, '--locked')
    if ($Offline) { $TaskCargoArgs += '--offline' }
    & cargo @TaskCargoArgs
    if ($LASTEXITCODE -ne 0) { throw "Android native $Operation failed with exit code $LASTEXITCODE" }
    if ($Operation -eq 'build') {
        $TaskLibrary = Join-Path $TaskEnvironment['CARGO_TARGET_DIR'] "$TaskTriple\$BuildProfile\libugn_worlds.so"
        if (-not (Test-Path -LiteralPath $TaskLibrary -PathType Leaf)) { throw 'The real Android game library was not produced' }
        [pscustomobject]@{version = $TaskVersion; abi = $Abi; qa_fast_iteration = [bool]$QaFastIteration; library = $TaskLibrary; bytes = (Get-Item -LiteralPath $TaskLibrary).Length} | ConvertTo-Json -Compress
    }
} finally {
    Pop-Location
    foreach ($TaskName in $TaskPrevious.Keys) {
        [Environment]::SetEnvironmentVariable($TaskName, $TaskPrevious[$TaskName], 'Process')
    }
}
