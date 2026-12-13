param(
    [string]$Dest = "$env:LOCALAPPDATA\Programs\OmegaAgent",
    [switch]$NoDoctor,
    [switch]$Yes,
    [switch]$DryRun,
    [switch]$NoShortcut,
    [switch]$NoPath,
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'
$Exe = Join-Path $PSScriptRoot 'omega.exe'
if (-not (Test-Path $Exe)) {
    $Exe = Join-Path (Join-Path $PSScriptRoot 'OmegaAgent') 'omega.exe'
}
if (-not (Test-Path $Exe)) {
    Write-Error "Could not locate omega.exe next to install.ps1."
    exit 1
}

$hasFlags = $PSBoundParameters.Count -gt 0
if (-not $hasFlags) {
    $cmdArgs = @('--setup')
} else {
    $fullDest = [System.IO.Path]::GetFullPath($Dest)
    $cmdArgs = @('--install', '--dest', $fullDest)
    if ($Quiet -or $Yes) { $cmdArgs += '--quiet' }
    if ($NoDoctor) { $cmdArgs += '--no-doctor' }
    if ($NoPath) { $cmdArgs += '--no-path' }
    if ($NoShortcut) { $cmdArgs += '--no-shortcut' }
}

if ($DryRun) {
    Write-Output "`"$Exe`" $($cmdArgs -join ' ')"
    exit 0
}

$p = Start-Process -FilePath $Exe -ArgumentList $cmdArgs -Wait -PassThru -NoNewWindow
exit $p.ExitCode
