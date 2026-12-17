param([Parameter(Mandatory=$true)][string]$File)
$ErrorActionPreference = 'Stop'
$name = [IO.Path]::GetFileName($File)
# NSIS calls !uninstfinalize on a temporary executable before embedding it.
# Identify that compiler invocation, not just any file with a .tmp suffix.
if ($name -match '^nst[0-9a-f]{1,4}\.tmp$') {
    $caller = (Get-CimInstance Win32_Process -Filter "ProcessId=$PID").ParentProcessId
    $parent = Get-Process -Id $caller
    if ($parent.ProcessName -eq 'cmd') {
        $caller = (Get-CimInstance Win32_Process -Filter "ProcessId=$caller").ParentProcessId
        $parent = Get-Process -Id $caller
    }
    if ($parent.ProcessName -ne 'makensis' -or
        [IO.Path]::GetDirectoryName($File) -ne $env:TEMP -or
        ![Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($File)).Contains('NullsoftInst')) {
        throw 'Unexpected NSIS uninstaller signing input'
    }
    $name = 'nsis-uninstaller'
}
$settings = Get-Content -Raw "$PSScriptRoot/../../frontend/src-tauri/windows-signing.json" | ConvertFrom-Json
$sign = $settings.bundle.windows.signCommand
$flags = @($sign.args | ForEach-Object { if ($_ -eq '%1') { $File } else { $_ } })
& $sign.cmd @flags
if ($LASTEXITCODE -ne 0) { throw 'SimplySign failed' }
$result = Get-AuthenticodeSignature -LiteralPath $File
if ($result.Status -ne 'Valid' -or $result.SignerCertificate.Thumbprint -ne $sign.args[2] -or !$result.TimeStamperCertificate) {
    throw 'Missing or invalid timestamped signature'
}
# Tauri restores the unsigned input after NSIS embeds the signed app.
# Keep the verified app for the final check in this temporary packaging directory.
if ($name -eq 'orien-wallet.exe') {
    $copy = Join-Path (Split-Path -Parent $env:ORIEN_SIGN_LOG) 'signed-wallet.exe'
    [IO.File]::Copy([IO.Path]::GetFullPath($File), $copy, $false)
    if ((Get-FileHash -LiteralPath $copy).Hash -ne (Get-FileHash -LiteralPath $File).Hash) {
        throw 'Signed wallet copy mismatch'
    }
}
Add-Content -LiteralPath $env:ORIEN_SIGN_LOG -Value $name
