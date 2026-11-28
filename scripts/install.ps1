# Meshly installer for Windows.
#   irm https://github.com/Abuhurera00/meshly/releases/latest/download/install.ps1 | iex
# Options (environment):
#   MESHLY_VERSION   release tag to install (default: latest)
#   MESHLY_INSTALL   install directory (default: %USERPROFILE%\.meshly\bin)
#   MESHLY_ARCHIVE   install from a local archive instead of downloading
$ErrorActionPreference = 'Stop'
$repo = 'Abuhurera00/meshly'
$dest = if ($env:MESHLY_INSTALL) { $env:MESHLY_INSTALL } else { Join-Path $env:USERPROFILE '.meshly\bin' }

if (-not [Environment]::Is64BitOperatingSystem) { throw 'Meshly needs 64-bit Windows.' }
# The x64 build also runs on Windows on ARM through emulation.
$asset = 'meshly-x86_64-pc-windows-msvc.zip'
$base = if ($env:MESHLY_VERSION) { "https://github.com/$repo/releases/download/$($env:MESHLY_VERSION)" } else { "https://github.com/$repo/releases/latest/download" }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ('meshly-' + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    $zip = Join-Path $tmp $asset
    if ($env:MESHLY_ARCHIVE) {
        Copy-Item $env:MESHLY_ARCHIVE $zip
    } else {
        Write-Host "Downloading $asset..."
        Invoke-WebRequest -UseBasicParsing -Uri "$base/$asset" -OutFile $zip
        $sumsFile = Join-Path $tmp 'SHA256SUMS'
        Invoke-WebRequest -UseBasicParsing -Uri "$base/SHA256SUMS" -OutFile $sumsFile
        $line = Get-Content $sumsFile | Where-Object { $_ -match ("\s" + [regex]::Escape($asset) + "\s*$") } | Select-Object -First 1
        if (-not $line) { throw "No checksum for $asset" }
        $expected = ($line -split '\s+')[0].ToLower()
        $actual = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
        if ($expected -ne $actual) { throw "Checksum mismatch for $asset" }
        Write-Host 'Checksum OK.'
    }
    Expand-Archive -Path $zip -DestinationPath $tmp -Force
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    Copy-Item (Join-Path $tmp 'meshly.exe') (Join-Path $dest 'meshly.exe') -Force
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (-not $userPath) { $userPath = '' }
if (-not (($userPath -split ';') -contains $dest)) {
    [Environment]::SetEnvironmentVariable('Path', ($userPath.TrimEnd(';') + ";$dest").TrimStart(';'), 'User')
    Write-Host "Added $dest to your user PATH (open a new terminal)."
}
Write-Host ''
Write-Host "Meshly installed to $dest\meshly.exe"
Write-Host 'Next:  meshly pair                    # pair a screen'
Write-Host '       meshly demo                    # see it work'
Write-Host '       meshly integrate claude-code   # connect your agent'
