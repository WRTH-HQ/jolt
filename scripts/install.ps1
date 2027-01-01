<#
.SYNOPSIS
  Install Jolt (compiler, bundled LLVM, core runtime, and standard library) on Windows.

.EXAMPLE
  powershell -c "irm https://raw.githubusercontent.com/WRTH-HQ/jolt/main/scripts/install.ps1 | iex"
#>
param(
  [string]$Version = $env:JOLT_VERSION,
  [string]$Dir = $(if ($env:JOLT_INSTALL) { $env:JOLT_INSTALL } elseif ($env:JOLT_HOME) { $env:JOLT_HOME } else { Join-Path $env:USERPROFILE ".jolt" }),
  [switch]$NoModifyPath,
  [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$PrevProgressPreference = $ProgressPreference
$ProgressPreference = "SilentlyContinue"
$Repo = "WRTH-HQ/jolt"
$Target = "windows-x86_64"
$UseColor = -not [bool]$env:NO_COLOR

function Format-PrettyPath([string]$PathValue) {
  if ($env:USERPROFILE -and $PathValue.StartsWith($env:USERPROFILE, [System.StringComparison]::OrdinalIgnoreCase)) {
    return "~" + $PathValue.Substring($env:USERPROFILE.Length)
  }
  return $PathValue
}

function Write-Tone([string]$Text, [string]$Color = "Gray", [switch]$NoNewline) {
  if ($UseColor) {
    if ($NoNewline) { Write-Host $Text -ForegroundColor $Color -NoNewline }
    else { Write-Host $Text -ForegroundColor $Color }
  } else {
    if ($NoNewline) { Write-Host $Text -NoNewline }
    else { Write-Host $Text }
  }
}

function Write-StepOk([string]$Label, [string]$Detail) {
  Write-Host "  " -NoNewline
  Write-Tone "✓" "Green" -NoNewline
  Write-Host (" {0,-10} " -f $Label) -NoNewline
  Write-Tone $Detail "DarkGray"
}

$TmpDir = $null
try {
  if (-not $Version) {
    if ($DryRun) {
      $Version = "latest"
    } else {
      $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers @{ "User-Agent" = "jolt-installer" }
      $Version = $release.tag_name
      if (-not $Version) {
        throw "Failed to resolve latest Jolt release tag from GitHub."
      }
    }
  }

  if ($Version -ne "latest" -and -not $Version.StartsWith("v")) {
    $Version = "v$Version"
  }

  $Archive = "jolt-$Version-$Target.zip"
  $BaseUrl = "https://github.com/$Repo/releases/download/$Version"
  $ArchiveUrl = "$BaseUrl/$Archive"
  $SumsUrl = "$BaseUrl/SHA256SUMS"
  $PrettyDir = Format-PrettyPath $Dir

  if ($DryRun) {
    Write-Tone "⚡ Jolt" "Yellow" -NoNewline
    Write-Host " $Version " -NoNewline
    Write-Tone "($Target)" "DarkGray"
    Write-Host "  install dir  $PrettyDir"
    Write-Host "  archive url  $ArchiveUrl"
    return
  }

  $TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("jolt-install-" + [System.Guid]::NewGuid().ToString("N"))
  New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

  $ArchivePath = Join-Path $TmpDir $Archive
  $SumsPath = Join-Path $TmpDir "SHA256SUMS"

  Write-Host ""
  Write-Tone "⚡ Jolt" "Yellow" -NoNewline
  Write-Host " $Version  " -NoNewline
  Write-Tone "($Target)" "DarkGray"
  Write-Host "  " -NoNewline
  Write-Tone "downloading  " "DarkGray" -NoNewline
  Write-Host $Archive

  Invoke-WebRequest -Uri $ArchiveUrl -OutFile $ArchivePath -UseBasicParsing

  try {
    Invoke-WebRequest -Uri $SumsUrl -OutFile $SumsPath -UseBasicParsing
    $expectedLine = Get-Content $SumsPath | Where-Object { $_ -match "\s+\*?$([regex]::Escape($Archive))$" } | Select-Object -First 1
    if ($expectedLine) {
      $expected = ($expectedLine -split "\s+")[0].ToLowerInvariant()
      $actual = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
      if ($actual -ne $expected) {
        throw "Checksum mismatch for $Archive (expected $expected, got $actual)"
      }
      Write-StepOk "verified" "SHA-256 checksum"
    }
  } catch {
    if ($_.Exception.Message -like "Checksum mismatch*") {
      throw
    }
  }

  $BinDir = Join-Path $Dir "bin"
  $JoltExe = Join-Path $BinDir "jolt.exe"
  $OldExe = "$JoltExe.old"
  if (Test-Path $OldExe) {
    Remove-Item -Force $OldExe -ErrorAction SilentlyContinue
  }
  if (Test-Path $JoltExe) {
    try {
      Move-Item -Path $JoltExe -Destination $OldExe -Force
    } catch {
      Remove-Item -Force $JoltExe -ErrorAction SilentlyContinue
    }
  }

  $StdDir = Join-Path $Dir "lib\std"
  if (Test-Path $StdDir) {
    Remove-Item -Recurse -Force $StdDir
  }
  New-Item -ItemType Directory -Force -Path $Dir | Out-Null
  Expand-Archive -Path $ArchivePath -DestinationPath $Dir -Force
  Write-StepOk "extracted" $PrettyDir

  $InstalledVer = (& $JoltExe --version 2>$null)
  if (-not $InstalledVer) { $InstalledVer = "jolt $Version" }
  if (Test-Path $OldExe) {
    Remove-Item -Force $OldExe -ErrorAction SilentlyContinue
  }

  Write-Host ""
  Write-Tone "✓" "Green" -NoNewline
  Write-Host " $InstalledVer was installed successfully!"

  $PrettyBin = Format-PrettyPath $BinDir
  if (-not $NoModifyPath) {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not $userPath) { $userPath = "" }
    $entries = $userPath -split ";" | Where-Object { $_ -ne "" }
    if ($entries -notcontains $BinDir) {
      $newPath = if ($userPath) { "$BinDir;$userPath" } else { $BinDir }
      [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
      Write-Host ""
      Write-Host "  Added $PrettyBin to your user PATH."
      Write-Host ""
      Write-Host "  To get started, restart your terminal or run:"
    } else {
      Write-Host ""
      Write-Host "  To get started, run:"
    }
    if (($env:PATH -split ";") -notcontains $BinDir) {
      $env:PATH = "$BinDir;$env:PATH"
    }
  } else {
    Write-Host ""
    Write-Host "  Add Jolt to your PATH:"
    Write-Host ""
    Write-Tone "    `$env:PATH = `"$BinDir;`$env:PATH`"" "Cyan"
    Write-Host ""
    Write-Host "  To get started, run:"
  }

  Write-Host ""
  Write-Tone "    jolt --help" "Cyan"
  if (Get-Command code -ErrorAction SilentlyContinue) {
    Write-Host ""
    Write-Host "  For VS Code support, run:"
    Write-Host ""
    Write-Tone "    code --install-extension wrth-hq.jolt" "Cyan"
  }
  Write-Host ""
} finally {
  $ProgressPreference = $PrevProgressPreference
  if ($TmpDir) {
    Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
  }
}
