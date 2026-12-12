# Standalone installer for Pickforge Talanton (Windows).
# Installs talanton.exe and the pickcheck.exe compatibility alias into a
# user-writable directory without Node.js or administrator elevation.
#
#   irm https://pickforge.dev/talanton/install.ps1 | iex
[CmdletBinding()]
param(
    [string]$Version = $env:TALANTON_VERSION,
    [string]$BinDir = $(if ($env:TALANTON_BIN_DIR) { $env:TALANTON_BIN_DIR } elseif ($env:PICKCHECK_BIN_DIR) { $env:PICKCHECK_BIN_DIR } else { Join-Path $env:LOCALAPPDATA "Pickforge\Talanton\bin" }),
    [string]$ReleaseBaseUrl = $(if ($env:TALANTON_RELEASE_BASE_URL) { $env:TALANTON_RELEASE_BASE_URL } else { "https://github.com/pickforge/pickcheck/releases" }),
    [string]$PublicKey = $(if ($env:TALANTON_PUBLIC_KEY) { $env:TALANTON_PUBLIC_KEY } else { "RWRnkKBrTv0B72xZ3csjZm6Lay5p+GIJInAMGP5zE4U51qZ6e2yJBEfT" }),
    [switch]$RequireSignature,
    [switch]$NoPathUpdate
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 -bor [Net.SecurityProtocolType]::Tls13

if ($env:TALANTON_REQUIRE_SIGNATURE -eq "1") {
    $RequireSignature = $true
}
if ($env:TALANTON_NO_PATH_UPDATE -eq "1") {
    $NoPathUpdate = $true
}

function Fetch-ReleaseFile {
    param([string]$Url, [string]$Dest)
    if ($Url.StartsWith("file://")) {
        $uri = [Uri]$Url
        $localPath = $uri.LocalPath
        if (-not (Test-Path -LiteralPath $localPath -PathType Leaf)) {
            throw "release file not found: $localPath"
        }
        Copy-Item -LiteralPath $localPath -Destination $Dest -Force
        return
    }
    if (-not $Url.StartsWith("https://")) {
        throw "refusing non-HTTPS release URL: $Url"
    }
    Invoke-WebRequest -Uri $Url -OutFile $Dest -UseBasicParsing
}

function Get-Sha256Hex {
    param([string]$Path)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $stream = [System.IO.File]::OpenRead($Path)
        try {
            $hash = $sha.ComputeHash($stream)
            return ([System.BitConverter]::ToString($hash) -replace "-", "").ToLowerInvariant()
        } finally {
            $stream.Dispose()
        }
    } finally {
        $sha.Dispose()
    }
}

function Expand-ZipFile {
    param([string]$ZipPath, [string]$DestDir)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    if (Test-Path -LiteralPath $DestDir) {
        Remove-Item -LiteralPath $DestDir -Recurse -Force
    }
    [System.IO.Compression.ZipFile]::ExtractToDirectory($ZipPath, $DestDir)
}

function Find-Binary {
    param([string]$UnpackDir, [string]$Target, [string]$Name)
    $candidates = @(
        (Join-Path $UnpackDir $Name),
        (Join-Path (Join-Path $UnpackDir "pickforge-talanton-$Target") $Name),
        (Join-Path (Join-Path $UnpackDir "pickcheck-$Target") $Name)
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return $candidate
        }
    }
    return $null
}

function Verify-BinaryRuns {
    param([string]$BinPath, [string]$ExpectedVersion)
    $printed = (& $BinPath --version 2>$null | Out-String).Trim()
    if ($printed -ne "talanton $ExpectedVersion" -and $printed -ne "pickcheck $ExpectedVersion") {
        throw "downloaded binary failed --version check (got: $printed)"
    }
}

function Install-BinaryWithBackup {
    param([string]$Source, [string]$Dest)
    $dir = Split-Path -Parent $Dest
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    $prev = "$Dest.prev"
    $staged = Join-Path $dir (".$(Split-Path -Leaf $Dest).install.$PID")
    Copy-Item -LiteralPath $Source -Destination $staged -Force
    if (Test-Path -LiteralPath $Dest -PathType Leaf) {
        $earlier = Join-Path $dir (".$(Split-Path -Leaf $Dest).earlier.$PID")
        $hadPrev = Test-Path -LiteralPath $prev -PathType Leaf
        if ($hadPrev) { Move-Item -LiteralPath $prev -Destination $earlier -Force }
        try {
            Move-Item -LiteralPath $Dest -Destination $prev -Force
            Move-Item -LiteralPath $staged -Destination $Dest -Force
            if ($hadPrev) { Remove-Item -LiteralPath $earlier -Force -ErrorAction SilentlyContinue }
        } catch {
            if (Test-Path -LiteralPath $prev -PathType Leaf) {
                Move-Item -LiteralPath $prev -Destination $Dest -Force -ErrorAction SilentlyContinue
            }
            if ($hadPrev -and (Test-Path -LiteralPath $earlier -PathType Leaf)) {
                Move-Item -LiteralPath $earlier -Destination $prev -Force -ErrorAction SilentlyContinue
            }
            Remove-Item -LiteralPath $staged -Force -ErrorAction SilentlyContinue
            throw
        }
    } else {
        Move-Item -LiteralPath $staged -Destination $Dest -Force
    }
}

function Ensure-UserPath {
    param([string]$Dir)
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    $parts = @()
    if ($current) {
        $parts = @($current.Split(";") | Where-Object { $_ -ne "" })
    }
    $normalized = $Dir.TrimEnd("\")
    $already = @($parts | Where-Object { $_.TrimEnd("\").Equals($normalized, [StringComparison]::OrdinalIgnoreCase) })
    if ($already.Count -eq 0) {
        $next = ($parts + $Dir) -join ";"
        [Environment]::SetEnvironmentVariable("Path", $next, "User")
        $sessionParts = @($env:Path.Split(";") | Where-Object { $_.TrimEnd("\").Equals($normalized, [StringComparison]::OrdinalIgnoreCase) })
        if ($sessionParts.Count -eq 0) {
            $env:Path = "$Dir;$env:Path"
        }
        Write-Host "Added $Dir to your User PATH. Restart open terminals to pick it up."
    }
}

$arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
if ($arch -ne [System.Runtime.InteropServices.Architecture]::X64) {
    throw "unsupported Windows architecture: $arch (x86_64 is supported)"
}
$target = "x86_64-pc-windows-msvc"

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("talanton-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $work -Force | Out-Null

try {
    $base = $ReleaseBaseUrl.TrimEnd("/")
    if ($Version) {
        $cleanVer = $Version.TrimStart("v")
        $manifestUrl = "$base/download/v$cleanVer/update.json"
    } else {
        $manifestUrl = "$base/latest/download/update.json"
    }

    $manifestPath = Join-Path $work "update.json"
    Fetch-ReleaseFile -Url $manifestUrl -Dest $manifestPath
    $manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $resolvedVersion = [string]$manifest.version
    if (-not $resolvedVersion) {
        throw "cannot read version from update.json"
    }
    if ($Version) {
        if ($resolvedVersion -ne $cleanVer) {
            throw "manifest version '$resolvedVersion' does not match requested '$cleanVer'"
        }
    } else {
        if ($null -eq $manifest.expires) {
            throw "the release update manifest has no expiry"
        }
        $nowUnix = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
        if ($nowUnix -gt [int64]$manifest.expires) {
            throw "the release update manifest has expired"
        }
    }

    $sigPath = Join-Path $work "update.json.minisig"
    Fetch-ReleaseFile -Url "$base/download/v$resolvedVersion/update.json.minisig" -Dest $sigPath
    $minisign = Get-Command minisign -ErrorAction SilentlyContinue
    if ($minisign) {
        & $minisign.Source -V -P $PublicKey -m $manifestPath -x $sigPath | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw "update.json signature verification failed"
        }
    } elseif ($RequireSignature) {
        throw "minisign is required (-RequireSignature) but not found in PATH"
    } else {
        Write-Warning "minisign not found; verified HTTPS manifest and SHA-256 (talanton update verifies Ed25519 natively)"
    }

    $primaryName = "pickforge-talanton-$target.zip"
    $legacyName = "pickcheck-$target.zip"
    $archiveName = $null
    $asset = $null
    if ($manifest.assets.PSObject.Properties.Name -contains $primaryName) {
        $archiveName = $primaryName
        $asset = $manifest.assets.$primaryName
    } elseif ($manifest.assets.PSObject.Properties.Name -contains $legacyName) {
        $archiveName = $legacyName
        $asset = $manifest.assets.$legacyName
    } else {
        throw "release manifest has no archive for $target"
    }

    $archivePath = Join-Path $work $archiveName
    Fetch-ReleaseFile -Url "$base/download/v$resolvedVersion/$archiveName" -Dest $archivePath

    $actualSize = (Get-Item -LiteralPath $archivePath).Length
    if ($actualSize -ne [int64]$asset.size) {
        throw "download size mismatch (expected $($asset.size), got $actualSize)"
    }
    $actualSha = Get-Sha256Hex -Path $archivePath
    if ($actualSha -ne ([string]$asset.sha256).ToLowerInvariant()) {
        throw "download SHA-256 mismatch (expected $($asset.sha256), got $actualSha)"
    }

    $unpackDir = Join-Path $work "unpacked"
    Expand-ZipFile -ZipPath $archivePath -DestDir $unpackDir

    $talantonExe = Find-Binary -UnpackDir $unpackDir -Target $target -Name "talanton.exe"
    $pickcheckExe = Find-Binary -UnpackDir $unpackDir -Target $target -Name "pickcheck.exe"
    if (-not $talantonExe -and -not $pickcheckExe) {
        throw "archive does not contain a talanton.exe binary"
    }

    $primarySrc = if ($talantonExe) { $talantonExe } else { $pickcheckExe }
    Verify-BinaryRuns -BinPath $primarySrc -ExpectedVersion $resolvedVersion
    $destTalanton = Join-Path $BinDir "talanton.exe"
    Install-BinaryWithBackup -Source $primarySrc -Dest $destTalanton

    $aliasSrc = if ($pickcheckExe) { $pickcheckExe } else { $primarySrc }
    Verify-BinaryRuns -BinPath $aliasSrc -ExpectedVersion $resolvedVersion
    $destPickcheck = Join-Path $BinDir "pickcheck.exe"
    Install-BinaryWithBackup -Source $aliasSrc -Dest $destPickcheck

    if (-not $NoPathUpdate) {
        Ensure-UserPath -Dir $BinDir
    }
    Write-Host "installed talanton $resolvedVersion to $destTalanton (compatibility alias: $destPickcheck)"
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
