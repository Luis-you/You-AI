[CmdletBinding()]
param(
    [switch]$VerifyPasswordControl
)

$ErrorActionPreference = "Stop"

function Get-VisualStudioMsvcBin {
    $vswhereCandidates = @(@(
        (Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"),
        (Join-Path $env:ProgramFiles "Microsoft Visual Studio\Installer\vswhere.exe")
    ) | Where-Object { Test-Path -LiteralPath $_ })

    if ($vswhereCandidates.Count -eq 0) {
        throw "Visual Studio locator (vswhere.exe) was not found."
    }

    $installationPath = & ($vswhereCandidates[0]) -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ([string]::IsNullOrWhiteSpace($installationPath)) {
        throw "No Visual Studio installation with the MSVC x64/x64 toolchain was found."
    }

    $toolset = Get-ChildItem -LiteralPath (Join-Path $installationPath.Trim() "VC\Tools\MSVC") -Directory |
        Sort-Object Name -Descending |
        Select-Object -First 1
    if ($null -eq $toolset) {
        throw "No MSVC toolset directory was found."
    }

    return Join-Path $toolset.FullName "bin\HostX64\x64"
}

function Invoke-PasswordControlVerification {
    param(
        [string]$ManifestPath
    )

    if ([Threading.Thread]::CurrentThread.ApartmentState -ne "STA") {
        throw "Password control verification requires an STA PowerShell session. Run it with powershell.exe -STA."
    }

    Add-Type -AssemblyName System.Windows.Forms
    $form = New-Object System.Windows.Forms.Form
    $input = New-Object System.Windows.Forms.TextBox
    try {
        $form.Text = "You AI P0-008 password redaction verification"
        $form.ClientSize = [System.Drawing.Size]::new(360, 112)
        $form.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedDialog
        $form.MaximizeBox = $false
        $form.MinimizeBox = $false
        $form.ShowInTaskbar = $false

        $input.UseSystemPasswordChar = $true
        $input.Location = [System.Drawing.Point]::new(24, 40)
        $input.Size = [System.Drawing.Size]::new(312, 23)
        $form.Controls.Add($input)
        $form.Show()
        $form.Activate()
        [System.Windows.Forms.Application]::DoEvents()

        $handle = "0x{0:X}" -f $form.Handle.ToInt64()
        $previousErrorActionPreference = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        try {
            $output = & cargo run --locked --manifest-path $ManifestPath --example p0_008_perception_poc -- --hwnd $handle 2>&1 |
                ForEach-Object { if ($_.ToString() -ne "System.Management.Automation.RemoteException") { $_.ToString() } }
            $exitCode = $LASTEXITCODE
        }
        finally {
            $ErrorActionPreference = $previousErrorActionPreference
        }
        $output | Write-Output
        if ($exitCode -ne 0) {
            throw "P0-008 password control verification failed with exit code $exitCode."
        }
        if (-not ($output -match "p0_008_uia_password_controls=[1-9][0-9]*")) {
            throw "P0-008 did not identify the temporary password control."
        }
        if (-not ($output -match "p0_008_uia_password_controls_redacted=true")) {
            throw "P0-008 did not confirm password control redaction."
        }
    }
    finally {
        $form.Close()
        $form.Dispose()
    }
}

$repositoryRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$manifestPath = Join-Path $repositoryRoot "src-tauri\Cargo.toml"
$portablePerlBin = Join-Path $repositoryRoot ".tmp-p0-007\strawberry-perl-tar\perl\bin"
$portablePerl = Join-Path $portablePerlBin "perl.exe"
$targetDirectory = Join-Path $repositoryRoot ".tmp-p0-008\cargo-target"
$sourcePath = Join-Path $repositoryRoot "src-tauri\src\bin\p0_008_perception_poc.rs"

foreach ($path in @($manifestPath, $portablePerl, $sourcePath)) {
    if (-not (Test-Path -LiteralPath $path)) {
        throw "Required local PoC dependency is missing: $path"
    }
}

$source = Get-Content -Raw -LiteralPath $sourcePath
if ($source -match "save_as_image|File::create|write_all") {
    throw "P0-008 source contains a prohibited screenshot persistence API."
}

$previousPath = $env:PATH
$previousPerl = $env:PERL
$previousCargoTargetDir = $env:CARGO_TARGET_DIR

try {
    $env:PATH = "$(Get-VisualStudioMsvcBin);$portablePerlBin;$previousPath"
    $env:PERL = $portablePerl
    $env:CARGO_TARGET_DIR = $targetDirectory

    & cargo test --locked --manifest-path $manifestPath --example p0_008_perception_poc -- --nocapture
    if ($LASTEXITCODE -ne 0) {
        throw "P0-008 unit tests failed with exit code $LASTEXITCODE."
    }

    $previousErrorActionPreference = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $output = & cargo run --locked --manifest-path $manifestPath --example p0_008_perception_poc 2>&1 |
            ForEach-Object { if ($_.ToString() -ne "System.Management.Automation.RemoteException") { $_.ToString() } }
        $exitCode = $LASTEXITCODE
    }
    finally {
        $ErrorActionPreference = $previousErrorActionPreference
    }
    $output | Write-Output
    if ($exitCode -ne 0) {
        throw "P0-008 perception PoC failed with exit code $exitCode."
    }

    foreach ($expected in @(
        "p0_008_monitor_count=",
        "p0_008_window_dpi=",
        "p0_008_frame=width:",
        "p0_008_uia_password_controls_redacted=true",
        "p0_008_status=passed"
    )) {
        if (-not ($output -match [regex]::Escape($expected))) {
            throw "P0-008 output is missing expected diagnostic: $expected"
        }
    }

    if ($VerifyPasswordControl) {
        Invoke-PasswordControlVerification -ManifestPath $manifestPath
    }
}
finally {
    $env:PATH = $previousPath
    $env:PERL = $previousPerl
    $env:CARGO_TARGET_DIR = $previousCargoTargetDir
}
