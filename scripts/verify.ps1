param(
    [string]$Exe = "dist\FamilyNext.exe",
    [string]$Dll = "crates\loader\payload\FamilyNext.dll"
)
$ErrorActionPreference = "Stop"

if (-not (Test-Path $Exe)) { throw "missing exe: $Exe" }
if (-not (Test-Path $Dll)) { throw "missing payload: $Dll" }

$exeBytes = [IO.File]::ReadAllBytes((Resolve-Path $Exe))
$dllBytes = [IO.File]::ReadAllBytes((Resolve-Path $Dll))
$latin = [Text.Encoding]::GetEncoding(28591)

if ($exeBytes.Length -lt 0x200) { throw "exe too small" }
if ($exeBytes[0] -ne 0x4D -or $exeBytes[1] -ne 0x5A) { throw "invalid DOS header" }
$pe = [BitConverter]::ToInt32($exeBytes, 0x3C)
if ($exeBytes[$pe] -ne 0x50 -or $exeBytes[$pe + 1] -ne 0x45) { throw "invalid PE header" }
if ([BitConverter]::ToUInt16($exeBytes, $pe + 4) -ne 0x8664) { throw "not x64" }

$exeStr = $latin.GetString($exeBytes)
if ($exeStr.IndexOf(".rsrc") -lt 0) { throw "missing .rsrc (icon/version resource)" }
if ($exeStr.IndexOf($latin.GetString($dllBytes)) -lt 0) { throw "embedded payload not found in exe" }

# 历史遗留名称检查（ASCII 与 UTF-16LE 两种编码）
$even = $exeBytes.Length - ($exeBytes.Length % 2)
$exeUtf16 = [Text.Encoding]::Unicode.GetString($exeBytes, 0, $even)
$dllStr = $latin.GetString($dllBytes)
foreach ($bad in @("SteamFamily", "SteamQD", "UnlockerV2")) {
    if ($exeStr.IndexOf($bad) -ge 0 -or $exeUtf16.IndexOf($bad) -ge 0) {
        throw "legacy string found in exe: $bad"
    }
    if ($dllStr.IndexOf($bad) -ge 0) {
        throw "legacy string found in payload: $bad"
    }
}

$sha = (Get-FileHash $Exe -Algorithm SHA256).Hash
$size = (Get-Item $Exe).Length
$dsha = (Get-FileHash $Dll -Algorithm SHA256).Hash
$dsize = (Get-Item $Dll).Length
Write-Host "OK exe=$Exe size=$size sha256=$sha"
Write-Host "OK dll=$Dll size=$dsize sha256=$dsha"
