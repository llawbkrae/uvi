#Requires -Version 7.0
<#
Đóng gói bản phát hành portable của uvi từ target/release/uvi.exe.

    pwsh ./scripts/package-release.ps1
    pwsh ./scripts/package-release.ps1 -SkipBuild

Mặc định script chạy `cargo build --release --locked` trước khi đóng gói. Workflow release
đã build riêng nên gọi với -SkipBuild (-NoBuild là alias). Kết quả:
    dist/uvi-v<version>-windows-x64.zip
    dist/uvi-v<version>-windows-x64.zip.sha256
    dist/update.json
Thiếu bất kỳ tệp bắt buộc nào thì script dừng với lỗi; không ký số, không tải lên.
Workflow release ký dist/update.json sau bước này để tạo dist/update.json.sig; script xóa
chữ ký cũ (nếu có) để không bao giờ còn chữ ký lệch với manifest/ZIP mới.
#>
[CmdletBinding()]
param(
    [Alias('NoBuild')]
    [switch]$SkipBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$stage = $null
Push-Location -LiteralPath $repoRoot
try {
    # Đọc version từ [workspace.package] trong Cargo.toml (không cần parser TOML ngoài).
    $version = $null
    $inWorkspacePackage = $false
    foreach ($line in Get-Content -LiteralPath (Join-Path $repoRoot 'Cargo.toml') -Encoding utf8) {
        $trim = $line.Trim()
        if ($trim -match '^\[(.+)\]$') {
            $inWorkspacePackage = ($Matches[1] -eq 'workspace.package')
            continue
        }
        if ($inWorkspacePackage -and $trim -match '^version\s*=\s*"([^"]+)"') {
            $version = $Matches[1]
            break
        }
    }
    if (-not $version) {
        throw "Khong doc duoc version tu [workspace.package] trong Cargo.toml."
    }
    if ($version -notmatch '^[0-9A-Za-z][0-9A-Za-z.+-]*$') {
        throw "Version khong hop le cho ten artifact: $version"
    }

    if (-not $SkipBuild) {
        & cargo build --release --locked
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release --locked that bai (exit code $LASTEXITCODE)."
        }
    }

    $files = [ordered]@{
        'target/release/uvi.exe'    = 'uvi.exe'
        'README.md'                 = 'README.md'
        'LICENSE'                   = 'LICENSE'
        'THIRD_PARTY_NOTICES.md'    = 'THIRD_PARTY_NOTICES.md'
        'third_party/cpui/LICENSE'  = 'third_party/cpui/LICENSE'
        'third_party/cpui/NOTICE'   = 'third_party/cpui/NOTICE'
    }
    foreach ($relative in $files.Keys) {
        $path = Join-Path $repoRoot $relative
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            throw "Thieu tep bat buoc: $relative. Hay build ban release truoc (cargo build --release --locked)."
        }
    }

    $artifactBase = "uvi-v$version-windows-x64"
    $distDir = Join-Path $repoRoot 'dist'
    New-Item -ItemType Directory -Path $distDir -Force | Out-Null
    $zipPath = Join-Path $distDir "$artifactBase.zip"
    $shaPath = "$zipPath.sha256"
    $manifestPath = Join-Path $distDir 'update.json'
    $signaturePath = "$manifestPath.sig"

    $stage = Join-Path ([System.IO.Path]::GetTempPath()) ("uvi-package-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $stage -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stage 'third_party/cpui') -Force | Out-Null

    foreach ($relative in $files.Keys) {
        $destination = Join-Path $stage $files[$relative]
        Copy-Item -LiteralPath (Join-Path $repoRoot $relative) -Destination $destination -Force
    }

    if (Test-Path -LiteralPath $zipPath) {
        Remove-Item -LiteralPath $zipPath -Force
    }
    if (Test-Path -LiteralPath $shaPath) {
        Remove-Item -LiteralPath $shaPath -Force
    }
    # Xóa manifest và chữ ký cũ để tránh upload chữ ký stale hoặc lệch với ZIP mới.
    if (Test-Path -LiteralPath $manifestPath) {
        Remove-Item -LiteralPath $manifestPath -Force
    }
    if (Test-Path -LiteralPath $signaturePath) {
        Remove-Item -LiteralPath $signaturePath -Force
    }
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipPath -CompressionLevel Optimal

    # Tự kiểm: ZIP phải chứa đúng tập tệp mong đợi, không thiếu/không thừa.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $expectedEntries = @($files.Values | ForEach-Object { $_ -replace '\\', '/' } | Sort-Object)
    $archive = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        $actualEntries = @(
            $archive.Entries |
                Where-Object { $_.FullName -notlike '*/' } |
                ForEach-Object { $_.FullName -replace '\\', '/' } |
                Sort-Object
        )
    }
    finally {
        $archive.Dispose()
    }
    $difference = Compare-Object -ReferenceObject $expectedEntries -DifferenceObject $actualEntries
    if ($difference) {
        throw "Noi dung ZIP khong khop danh sach tep mong doi: $($actualEntries -join ', ')"
    }

    $hash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $zipName = [System.IO.Path]::GetFileName($zipPath)
    $shaContent = "$hash  $zipName`n"
    [System.IO.File]::WriteAllText($shaPath, $shaContent, [System.Text.UTF8Encoding]::new($false))

    # Manifest cập nhật theo hợp đồng app đọc: giữ đúng thứ tự trường bằng [ordered].
    $manifest = [ordered]@{
        schema     = 1
        version    = $version
        tag        = "v$version"
        prerelease = $version.Split('+')[0].Contains('-')
        asset      = [ordered]@{
            name   = $zipName
            size   = (Get-Item -LiteralPath $zipPath).Length
            sha256 = $hash
        }
    }
    $manifestJson = ConvertTo-Json -InputObject $manifest -Depth 4
    [System.IO.File]::WriteAllText($manifestPath, $manifestJson, [System.Text.UTF8Encoding]::new($false))

    Write-Host "Da tao ZIP: $zipPath"
    Write-Host "Da tao SHA-256: $shaPath"
    Write-Host "Da tao manifest cap nhat: $manifestPath"
    Write-Host "SHA-256: $hash"
}
finally {
    if ($stage -and (Test-Path -LiteralPath $stage)) {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
    Pop-Location
}
