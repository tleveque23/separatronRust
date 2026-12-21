# Builds the Windows packages in dist\: Separatron-<version>-windows-x64-setup.exe (Inno Setup 6)
# and Separatron-<version>-windows-x64.zip (the same folder, to run without installing).
#   powershell -File packaging\windows\build.ps1
# Both hold separatron.exe, uv.exe beside it (where the engine looks first) and the Python workers
# in worker\. uv: $env:UV if set, else the one on PATH. Inno Setup: $env:ISCC if set, else iscc on
# PATH, else its usual folder.
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$repo = (Resolve-Path (Join-Path $here '..\..')).Path
$dist = Join-Path $repo 'dist'
$version = (Select-String -Path (Join-Path $repo 'Cargo.toml') -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value

$uv = $env:UV
if (-not $uv) { $uv = (Get-Command uv.exe -ErrorAction SilentlyContinue).Source }
if (-not $uv -or -not (Test-Path $uv)) { throw 'uv.exe not found: set UV or install it (https://docs.astral.sh/uv/)' }

$iscc = $env:ISCC
if (-not $iscc) { $iscc = (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source }
if (-not $iscc) {
  foreach ($folder in @("${env:ProgramFiles(x86)}\Inno Setup 6", "$env:ProgramFiles\Inno Setup 6", "$env:LOCALAPPDATA\Programs\Inno Setup 6")) {
    if (Test-Path "$folder\ISCC.exe") { $iscc = "$folder\ISCC.exe"; break }
  }
}
if (-not $iscc) { throw 'Inno Setup 6 not found: set ISCC or install it (https://jrsoftware.org/isinfo.php)' }

Push-Location $repo
try {
  cargo build --release --locked -p separatron-app
  if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally { Pop-Location }

$stage = Join-Path $dist "Separatron-$version-windows-x64"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path (Join-Path $stage 'worker') | Out-Null
Copy-Item (Join-Path $repo 'target\release\separatron.exe') $stage
Copy-Item $uv (Join-Path $stage 'uv.exe')
Get-ChildItem -Path (Join-Path $repo 'worker') -Recurse -File |
  Where-Object { $_.Extension -ne '.pyc' -and $_.FullName -notmatch '\\__pycache__\\' } |
  ForEach-Object {
    $relative = $_.FullName.Substring((Join-Path $repo 'worker').Length + 1)
    $target = Join-Path (Join-Path $stage 'worker') $relative
    New-Item -ItemType Directory -Force -Path (Split-Path $target) | Out-Null
    Copy-Item $_.FullName $target
  }

# The app's license and those of what it includes (THIRD-PARTY-NOTICES.md).
$licenses = Join-Path $stage 'licenses'
New-Item -ItemType Directory -Force -Path $licenses | Out-Null
Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $licenses 'LICENSE.txt')
Copy-Item (Join-Path $repo 'THIRD-PARTY-NOTICES.md') $licenses
Copy-Item (Join-Path $repo 'licenses\*') $licenses
Copy-Item (Join-Path $repo 'crates\separatron-audio\vendor\signalsmith-stretch\LICENSE.txt') (Join-Path $licenses 'signalsmith-stretch.txt')
Copy-Item (Join-Path $repo 'crates\separatron-audio\vendor\signalsmith-linear\LICENSE.txt') (Join-Path $licenses 'signalsmith-linear.txt')
Copy-Item (Join-Path $repo 'crates\separatron-app\fonts\OFL.txt') (Join-Path $licenses 'inter-ofl.txt')
Copy-Item (Join-Path $repo 'crates\separatron-app\fonts\LIBERATION-OFL.txt') (Join-Path $licenses 'liberation-mono-ofl.txt')
Copy-Item (Join-Path $repo 'crates\separatron-app\fonts\LUCIDE-LICENSE.txt') (Join-Path $licenses 'lucide.txt')

$zip = Join-Path $dist "Separatron-$version-windows-x64.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path $stage -DestinationPath $zip
Write-Host "built $zip"

& $iscc "/DAppVersion=$version" "/DSourceDir=$stage" "/DOutputDir=$dist" (Join-Path $here 'separatron.iss')
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }
Write-Host "built $(Join-Path $dist "Separatron-$version-windows-x64-setup.exe")"
