$ErrorActionPreference = 'Continue'
$root = 'D:\vphone-win\vphone-linux-0.5\reims-vgpu'
Set-Location $root
$env:PATH = "C:\msys64\mingw64\bin;$env:PATH"
$exe = Get-ChildItem -Recurse -Filter 'reims_graphics-*.exe' "$root\target\x86_64-pc-windows-gnu\debug" -ErrorAction SilentlyContinue |
  Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $exe) { 'NO_EXE'; exit 1 }
"EXE=$($exe.FullName)"
$list = & $exe.FullName --list --format terse 2>&1
$names = @()
foreach ($l in $list) { if ($l -match '^(.+): test$') { $names += $Matches[1] } }
"LISTED=$($names.Count)"
$pass = 0; $fail = @()
foreach ($n in $names) {
  $null = & $exe.FullName --exact $n --test-threads=1 2>&1
  if ($LASTEXITCODE -eq 0) { $pass++ } else { $fail += $n }
}
"TOTAL=$($names.Count) PASS=$pass FAIL=$($fail.Count)"
$fail | ForEach-Object { "FAIL: $_" }
'SERIAL_DONE'
