param([Parameter(Mandatory=$true)][string]$File)
$ErrorActionPreference = 'Stop'
$settings = Get-Content -Raw "$PSScriptRoot/../../frontend/src-tauri/windows-signing.json" | ConvertFrom-Json
$sign = $settings.bundle.windows.signCommand
$flags = @($sign.args | ForEach-Object { if ($_ -eq '%1') { $File } else { $_ } })
& $sign.cmd @flags
if ($LASTEXITCODE -ne 0) { throw 'SimplySign failed' }
$result = Get-AuthenticodeSignature -LiteralPath $File
if ($result.Status -ne 'Valid' -or $result.SignerCertificate.Thumbprint -ne $sign.args[2] -or !$result.TimeStamperCertificate) {
    throw 'Missing or invalid timestamped signature'
}
Add-Content -LiteralPath $env:ORIEN_SIGN_LOG -Value ([IO.Path]::GetFileName($File))
