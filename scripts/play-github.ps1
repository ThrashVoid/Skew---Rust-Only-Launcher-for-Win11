# Answers as GitHub does when Skew asks for the newest version, with a setup that is not published yet. For update-test.ps1,
# which sends api.github.com and github.com to this computer. The first download is not what it should be.
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Version, [Parameter(Mandatory)][string]$Log)
$ErrorActionPreference = "Stop"
function Tell($t) { Add-Content $Log $t }
try {
  $repo = "ThrashVoid/Skew---Rust-Only-Launcher-for-Win11"
  $names = "api.github.com", "github.com"
  $cert = New-SelfSignedCertificate -DnsName $names -CertStoreLocation Cert:\LocalMachine\My
  $hash = $cert.Thumbprint
  $trusted = [Security.Cryptography.X509Certificates.X509Store]::new("Root", "LocalMachine")
  $trusted.Open("ReadWrite")
  $trusted.Add([Security.Cryptography.X509Certificates.X509Certificate2]::new($cert.Export("Cert")))
  $trusted.Close()
  $web = [Net.HttpListener]::new()
  foreach ($n in $names) {
    Tell (netsh http add sslcert hostnameport=${n}:443 certhash=$hash certstorename=MY "appid={5b1a7a52-6f0e-4c39-9c34-6f4e2d1f7a10}" | Out-String).Trim()
    $web.Prefixes.Add("https://${n}:443/")
  }
  $bytes = [IO.File]::ReadAllBytes($Setup)
  $file = "https://github.com/$repo/releases/download/v$Version/Skew-Setup.exe"
  $answer = @{
    tag_name = "v$Version"; draft = $false; prerelease = $false; html_url = "https://github.com/$repo/releases/tag/v$Version"; body = "## New`n`n- This is only a test"
    assets = @(
      @{ name = "Readme.txt"; size = 5; digest = "sha256:$('0' * 64)"; url = "https://api.github.com/repos/$repo/releases/assets/1"; browser_download_url = "https://github.com/$repo/releases/download/v$Version/Readme.txt" }
      @{ name = "Skew-Setup.exe"; size = $bytes.Length; digest = "sha256:$((Get-FileHash $Setup).Hash.ToLower())"; url = "https://api.github.com/repos/$repo/releases/assets/2"; browser_download_url = $file }
    )
  } | ConvertTo-Json -Depth 5
  $web.Start()
  Tell "ready"
  $downloads = 0
  while ($true) {
    $c = $web.GetContext(); $url = $c.Request.Url.AbsoluteUri
    try {
      $b = [Text.Encoding]::UTF8.GetBytes($answer)
      if ($url -eq $file) {
        $b = $bytes; $downloads++
        if ($downloads -eq 1) { $b = $bytes.Clone(); $b[$b.Length / 2] = $b[$b.Length / 2] -bxor 1 }
      } elseif ($url -ne "https://api.github.com/repos/$repo/releases/latest") { $c.Response.StatusCode = 404; $b = [byte[]]@() }
      Tell "$($c.Response.StatusCode) $url"
      $c.Response.ContentLength64 = $b.Length
      $c.Response.OutputStream.Write($b, 0, $b.Length)
      $c.Response.Close()
    } catch { Tell "$url ended early: $_" }
  }
} catch { Tell "failed: $_" }
