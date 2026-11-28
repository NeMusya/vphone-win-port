$ErrorActionPreference = 'Stop'
foreach ($r in @('reims-vgpu', 'metal2vulkan', 'qemu')) {
  $root = Join-Path 'D:\vphone-win\vphone-linux-0.5' $r
  Set-Location $root
  $latin1 = [Text.Encoding]::GetEncoding(28591)
  $files = @()
  foreach ($l in (git ls-files --eol)) {
    if ($l -match '^i/lf\s+w/crlf') { $files += ($l -split "`t", 2)[1] }
  }
  $n = 0
  foreach ($f in $files) {
    $p = Join-Path $root $f
    $t = $latin1.GetString([IO.File]::ReadAllBytes($p))
    $t2 = $t.Replace("`r`n", "`n")
    if ($t2.Length -ne $t.Length) {
      [IO.File]::WriteAllBytes($p, $latin1.GetBytes($t2))
      $n++
    }
  }
  Write-Output ("$r converted: $n of " + $files.Count)
}
Write-Output 'ALL_DONE'
