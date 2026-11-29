$ErrorActionPreference = 'Stop'

$cpu = Get-CimInstance -ClassName Win32_Processor | Select-Object -First 1
$arch = switch ($cpu.Architecture) {
    9 { 'x64' }
    12 { 'arm64' }
    default { throw 'Squirrel supports Windows on x64 and ARM64.' }
}

$repo = 'jierqiu1204-star/Squirrel'
$name = "squ-windows-$arch.zip"
$releaseEndpoint = "repos/$repo/releases/latest"
$useGh = $false
try {
    $release = Invoke-RestMethod -UseBasicParsing -Uri "https://api.github.com/$releaseEndpoint"
} catch {
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { throw }
    $metadata = gh api --hostname github.com $releaseEndpoint
    if ($LASTEXITCODE -ne 0) { throw 'Could not read the Squirrel release.' }
    $release = ($metadata -join [Environment]::NewLine) | ConvertFrom-Json
    $useGh = $true
}
$asset = $release.assets | Where-Object { $_.name -eq $name }
if ($asset.digest -notmatch '^sha256:[0-9a-f]{64}$') {
    throw "No SHA-256 digest available for $name."
}

$stage = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $stage | Out-Null
try {
    $zip = Join-Path $stage $name
    if ($useGh) {
        gh release download $release.tag_name --repo "github.com/$repo" --pattern $name --dir $stage
        if ($LASTEXITCODE -ne 0) { throw "Could not download $name." }
    } else {
        Invoke-WebRequest -UseBasicParsing -Uri $asset.browser_download_url -OutFile $zip
    }
    $hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
    if ("sha256:$hash" -ne $asset.digest) { throw "SHA-256 verification failed for $name." }

    $package = Join-Path $stage 'squirrel'
    Expand-Archive -LiteralPath $zip -DestinationPath $package
    & (Join-Path $package 'install.cmd')
    if ($LASTEXITCODE -ne 0) { throw 'Could not install Squirrel.' }

    $installedVersion = & (Join-Path $env:LOCALAPPDATA 'Programs\Squirrel\squ.exe') --version
    if ($LASTEXITCODE -ne 0) { throw 'Could not verify the installed Squirrel executable.' }
    $expectedVersion = 'squ ' + ($release.tag_name -replace '^v', '')
    if ($installedVersion -ne $expectedVersion) {
        throw "Expected $expectedVersion after installation, got $installedVersion."
    }
    Write-Output $installedVersion
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
}
