<#
.SYNOPSIS
  Install Jolt (compiler, bundled LLVM, core runtime, and standard library) on Windows.

.EXAMPLE
  powershell -c "irm https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.ps1 | iex"
#>
param(
  [string]$Version = $env:JOLT_VERSION,
  [string]$Dir = $(if ($env:JOLT_INSTALL) { $env:JOLT_INSTALL } elseif ($env:JOLT_HOME) { $env:JOLT_HOME } else { Join-Path $env:USERPROFILE ".jolt" }),
  [switch]$NoModifyPath,
  [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$Repo = "rink3y/jolt"
$Target = "windows-x86_64"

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

$Archive = "jolt-$Version-$Target.zip"
$BaseUrl = "https://github.com/$Repo/releases/download/$Version"
$ArchiveUrl = "$BaseUrl/$Archive"
$SumsUrl = "$BaseUrl/SHA256SUMS"

if ($DryRun) {
  Write-Host "target:      $Target"
  Write-Host "version:     $Version"
  Write-Host "install dir: $Dir"
  Write-Host "archive url: $ArchiveUrl"
  exit 0
}

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("jolt-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
  $ArchivePath = Join-Path $TmpDir $Archive
  $SumsPath = Join-Path $TmpDir "SHA256SUMS"

  Write-Host "Downloading Jolt $Version ($Target)..."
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
    }
  } catch {
    if ($_.Exception.Message -like "Checksum mismatch*") {
      throw
    }
  }

  $StdDir = Join-Path $Dir "lib\std"
  if (Test-Path $StdDir) {
    Remove-Item -Recurse -Force $StdDir
  }
  New-Item -ItemType Directory -Force -Path $Dir | Out-Null
  Expand-Archive -Path $ArchivePath -DestinationPath $Dir -Force

  $BinDir = Join-Path $Dir "bin"
  $JoltExe = Join-Path $BinDir "jolt.exe"
  $InstalledVer = (& $JoltExe --version 2>$null)
  if (-not $InstalledVer) { $InstalledVer = "jolt $Version" }
  Write-Host "Installed $InstalledVer to $Dir"

  if (-not $NoModifyPath) {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not $userPath) { $userPath = "" }
    $entries = $userPath -split ";" | Where-Object { $_ -ne "" }
    if ($entries -notcontains $BinDir) {
      $newPath = if ($userPath) { "$BinDir;$userPath" } else { $BinDir }
      [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
      Write-Host ""
      Write-Host "Added $BinDir to your user PATH."
      Write-Host "Restart your terminal, or run 'jolt --help' in this window."
    }
    if (($env:PATH -split ";") -notcontains $BinDir) {
      $env:PATH = "$BinDir;$env:PATH"
    }
  } else {
    Write-Host ""
    Write-Host "Add Jolt to your PATH:"
    Write-Host "  `$env:PATH = `"$BinDir;`$env:PATH`""
  }

  Write-Host ""
  Write-Host "Run 'jolt --help' to get started."
} finally {
  Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}
