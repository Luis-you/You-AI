[CmdletBinding()]
param(
    [switch]$BuildTauri
)

$ErrorActionPreference = "Stop"

function Get-VisualStudioMsvcBin {
    $vswhereCandidates = @(@(
        (Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"),
        (Join-Path $env:ProgramFiles "Microsoft Visual Studio\Installer\vswhere.exe")
    ) | Where-Object { Test-Path -LiteralPath $_ })

    if ($vswhereCandidates.Count -eq 0) {
        throw "Visual Studio locator (vswhere.exe) was not found. Install the existing Visual Studio C++ workload before running this PoC."
    }

    $installationPath = & ($vswhereCandidates[0]) -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ([string]::IsNullOrWhiteSpace($installationPath)) {
        throw "No Visual Studio installation with the MSVC x64/x64 toolchain was found."
    }

    $toolRoot = Join-Path $installationPath.Trim() "VC\Tools\MSVC"
    $toolset = Get-ChildItem -LiteralPath $toolRoot -Directory |
        Sort-Object Name -Descending |
        Select-Object -First 1
    if ($null -eq $toolset) {
        throw "No MSVC toolset directory was found under: $toolRoot"
    }

    $msvcBin = Join-Path $toolset.FullName "bin\HostX64\x64"
    if (-not (Test-Path -LiteralPath $msvcBin)) {
        throw "The MSVC x64 compiler directory was not found: $msvcBin"
    }

    return $msvcBin
}

$repositoryRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$portablePerlBin = Join-Path $repositoryRoot ".tmp-p0-007\strawberry-perl-tar\perl\bin"
$portablePerl = Join-Path $portablePerlBin "perl.exe"
$manifestPath = Join-Path $repositoryRoot "src-tauri\Cargo.toml"

foreach ($path in @($portablePerl, $manifestPath)) {
    if (-not (Test-Path -LiteralPath $path)) {
        throw "Required local PoC dependency is missing: $path"
    }
}

$msvcBin = Get-VisualStudioMsvcBin
$previousPath = $env:PATH
$previousPerl = $env:PERL
$previousCargoTargetDir = $env:CARGO_TARGET_DIR

try {
    # SQLCipher's vendored OpenSSL build invokes Perl and cl.exe in this process only.
    $env:PATH = "$portablePerlBin;$msvcBin;$previousPath"
    $env:PERL = $portablePerl

    & cargo test --locked --manifest-path $manifestPath storage_poc::tests::sqlcipher_fts5_vec_and_migrations_work_together -- --exact --nocapture
    if ($LASTEXITCODE -ne 0) {
        throw "P0-007 storage PoC test failed with exit code $LASTEXITCODE."
    }

    if ($BuildTauri) {
        $env:CARGO_TARGET_DIR = Join-Path $repositoryRoot ".tmp-p0-007\tauri-debug-target"
        & pnpm tauri build --debug --no-bundle
        if ($LASTEXITCODE -ne 0) {
            throw "P0-007 Tauri debug build failed with exit code $LASTEXITCODE."
        }

        $executable = Join-Path $env:CARGO_TARGET_DIR "debug\you-ai.exe"
        if (-not (Test-Path -LiteralPath $executable)) {
            throw "Tauri reported success but the executable is missing: $executable"
        }
        Write-Output "P0-007 Tauri executable: $executable"
    }
}
finally {
    $env:PATH = $previousPath
    $env:PERL = $previousPerl
    $env:CARGO_TARGET_DIR = $previousCargoTargetDir
}
