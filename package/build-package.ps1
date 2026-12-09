param(
    [switch]$DebugBuild
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot
$CargoToml = Join-Path $RepoRoot 'src-tauri\Cargo.toml'
$Version = (Select-String -Path $CargoToml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
if (-not $Version) { throw "Could not parse version from $CargoToml" }

$ProfileDir = if ($DebugBuild) { 'debug' } else { 'release' }
Write-Host "Building Simple Harness v$Version ($ProfileDir)..."

Push-Location $RepoRoot
try {
    npm --prefix ui run build
    if ($LASTEXITCODE -ne 0) { throw "UI build failed" }

    Push-Location (Join-Path $RepoRoot 'src-tauri')
    try {
        if ($DebugBuild) {
            cargo build --bins
        } else {
            cargo build --release --bins
        }
        if ($LASTEXITCODE -ne 0) { throw "Cargo build failed" }
    } finally {
        Pop-Location
    }

    $TargetDir = Join-Path $RepoRoot "src-tauri\target\$ProfileDir"
    $DistDir = Join-Path $RepoRoot 'dist'
    $StageDir = Join-Path $DistDir "stage-v$Version"
    $AppDir = Join-Path $StageDir 'SimpleHarness'
    if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
    New-Item -ItemType Directory -Force -Path $AppDir | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $AppDir 'profiles') | Out-Null

    Copy-Item (Join-Path $TargetDir 'harness.exe') $AppDir
    Copy-Item (Join-Path $TargetDir 'harness-ask.exe') $AppDir
    Copy-Item (Join-Path $RepoRoot 'package\install.ps1') $AppDir
    if (Test-Path (Join-Path $RepoRoot 'profiles\example.json')) {
        Copy-Item (Join-Path $RepoRoot 'profiles\example.json') (Join-Path $AppDir 'profiles\example.json')
    }

    # INSTALLER marker (ASCII, CRLF, no trailing newline)
    $InstallerMarker = "Simple Harness install engine 1 (harness.exe $Version)`r`nharness.exe --install --dest DIR [--quiet] [--no-path] [--no-shortcut] [--desktop] [--no-doctor] [--close-running] [--out FILE]"
    [System.IO.File]::WriteAllText((Join-Path $AppDir 'INSTALLER'), $InstallerMarker, [System.Text.Encoding]::ASCII)

    # INSTALL.txt
    $InstallTxt = "Simple Harness v$Version (Antigravity Edition)`r`n`r`nREQUIRES, already installed: Antigravity CLI (agy) 1.5.0 or newer on PATH (signed in), and the Microsoft Edge WebView2 Runtime.`r`n`r`nRun 'Setup Simple Harness.cmd' from the unzipped folder to install."
    [System.IO.File]::WriteAllText((Join-Path $AppDir 'INSTALL.txt'), $InstallTxt, [System.Text.Encoding]::UTF8)

    # Setup Simple Harness.cmd
    $SetupCmd = "@echo off`r`nif not exist `"%~dp0SimpleHarness\harness.exe`" ( echo Unzip the whole package first ^(Extract All^), then run `"Setup Simple Harness.cmd`" from the unzipped folder. & pause & exit /b 1 )`r`nstart `"`" `"%~dp0SimpleHarness\harness.exe`" --setup`r`n"
    [System.IO.File]::WriteAllText((Join-Path $StageDir 'Setup Simple Harness.cmd'), $SetupCmd, [System.Text.Encoding]::ASCII)

    # Build STORE zip (compatible with pure-Rust zipread.rs) using Python zipfile.ZIP_STORED
    $ZipPath = Join-Path $DistDir "SimpleHarness-v$Version-win-x64.zip"
    if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
    python -c "import pathlib, zipfile, sys; root=pathlib.Path(sys.argv[1]); out=pathlib.Path(sys.argv[2]); zf=zipfile.ZipFile(out,'w',compression=zipfile.ZIP_STORED); [zf.write(p, p.relative_to(root).as_posix()) for p in sorted(root.rglob('*')) if p.is_file()]; zf.close()" "$StageDir" "$ZipPath"
    if ($LASTEXITCODE -ne 0) { throw "ZIP packaging failed" }

    # Build self-extracting SimpleHarness-Setup-v<ver>.exe by patching PAYLOAD_INFO inside harness-setup.exe stub
    $StubExe = Join-Path $TargetDir 'harness-setup.exe'
    $SetupExe = Join-Path $DistDir "SimpleHarness-Setup-v$Version.exe"
    python -c "import hashlib, pathlib, struct, sys; stub=bytearray(pathlib.Path(sys.argv[1]).read_bytes()); pay=pathlib.Path(sys.argv[2]).read_bytes(); ver=sys.argv[3].encode('utf-8')[:31]; magic=b'SH-PAYLOAD-V1\x00\x00\x00'; idx=stub.find(magic); assert idx>=0 and stub.find(magic, idx+1)==-1, 'magic must appear once'; sha=hashlib.sha256(pay).digest(); hdr=magic+struct.pack('<QQ', len(stub), len(pay))+sha+ver.ljust(32, b'\x00')+bytes(32); stub[idx:idx+128]=hdr; pathlib.Path(sys.argv[4]).write_bytes(bytes(stub)+pay)" "$StubExe" "$ZipPath" "$Version" "$SetupExe"
    if ($LASTEXITCODE -ne 0) { throw "SFX packaging failed" }

    Remove-Item -Recurse -Force $StageDir

    function Get-Sha256Hex([string]$FilePath) {
        $sha = [System.Security.Cryptography.SHA256]::Create()
        $stream = [System.IO.File]::OpenRead($FilePath)
        try {
            $bytes = $sha.ComputeHash($stream)
            return ([System.BitConverter]::ToString($bytes) -replace '-', '').ToLowerInvariant()
        } finally {
            $stream.Dispose()
            $sha.Dispose()
        }
    }

    $ZipHash = Get-Sha256Hex $ZipPath
    $ExeHash = Get-Sha256Hex $SetupExe
    $ZipSize = (Get-Item $ZipPath).Length
    $ExeSize = (Get-Item $SetupExe).Length

    $Sums = "$ZipHash  $(Split-Path -Leaf $ZipPath)`r`n$ExeHash  $(Split-Path -Leaf $SetupExe)`r`n"
    [System.IO.File]::WriteAllText((Join-Path $DistDir 'SHA256SUMS.txt'), $Sums, [System.Text.Encoding]::ASCII)

    Write-Host "Built:"
    Write-Host "  | ``$(Split-Path -Leaf $ZipPath)`` | $([math]::Round($ZipSize/1MB, 2)) MB | ``$ZipHash`` |"
    Write-Host "  | ``$(Split-Path -Leaf $SetupExe)`` | $([math]::Round($ExeSize/1MB, 2)) MB | ``$ExeHash`` |"
} finally {
    Pop-Location
}
