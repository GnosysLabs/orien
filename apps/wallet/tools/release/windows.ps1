param([Parameter(Mandatory=$true)][string]$Version,
      [Parameter(Mandatory=$true)][string]$Expected,
      [switch]$Publish)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
Set-Location "$PSScriptRoot/apps/wallet/frontend/src-tauri"
$binary = 'target/release/orien-wallet.exe'
if ((Get-FileHash $binary).Hash -ne $Expected) { throw 'Windows build mismatch' }
$flags = @('bundle','--ci','--bundles','nsis','--config','no-updater.json','--config','no-frontend.json')
if ($Publish) {
  if (!(Get-Process SimplySignDesktop -ErrorAction SilentlyContinue)) { throw 'Sign in to SimplySign on the Windows PC' }
  $config = Get-Content -Raw windows-signing.json | ConvertFrom-Json
  $sign = $config.bundle.windows.signCommand
  $signerId = $sign.args[2]
  $env:ORIEN_SIGN_LOG = "$PSScriptRoot/signatures.log"
  $sign.cmd = 'powershell.exe'
  $sign.args = @('-NoProfile','-NonInteractive','-File',"$PSScriptRoot/apps/wallet/tools/release/sign-windows.ps1",'%1')
  [IO.File]::WriteAllText("$pwd/release-sign.json", ($config | ConvertTo-Json -Depth 10), (New-Object Text.UTF8Encoding($false)))
  $flags += @('--config','release-sign.json')
} else {
  $flags += '--no-sign'
}
& cargo tauri @flags
if ($LASTEXITCODE -ne 0) { throw 'Packaging failed' }
$file = "target/release/bundle/nsis/Orien Wallet_${Version}_x64-setup.exe"
if ($Publish) {
  $signed = @(Get-Content -LiteralPath $env:ORIEN_SIGN_LOG)
  if ($signed.Count -lt 3 -or !($signed -contains 'orien-wallet.exe') -or !($signed -match 'uninstall')) {
    throw 'Expected app, uninstaller and installer signatures'
  }
  foreach ($f in @($file,$binary)) {
    $cert = Get-AuthenticodeSignature -LiteralPath $f
    if ($cert.Status -ne 'Valid' -or $cert.SignerCertificate.Thumbprint -ne $signerId) { throw 'Invalid certificate' }
  }
}
Copy-Item -LiteralPath $file "$PSScriptRoot/setup.exe"
Write-Output ("SETUP=" + (Get-FileHash "$PSScriptRoot/setup.exe").Hash.ToLower())
