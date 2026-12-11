# shortpath-gate.ps1 — 1.1.22 「윈 설치 첫날 붉은 줄」 상시 단언(TICKET=cysr-1122-win-firstday-fix · master#8ac12e4d C-1)
#
# 무엇을 지키는가: 윈에서 preflight 가 짧은 PATH(동봉 runtime·git·node 없음)·cys 환경값 없이 불려도
#   ① javis_select --self-test rc 0(C35 자가 시험이 호스트 sh 에 기대지 않음)
#   ② preflight 보고 모드 --only C35·C43·C20 → C35 PASS · C43·C20 은 FAIL 아님(동봉 uvx·uv 를 탐침이 찾음 · nlm 미설치 = WARN)
#   ③ 그 실행이 runtime 봉인 어긋남을 늘리지 않음(전후 대조 · 새 설치면 전후 모두 0)
# 를 단언한다. 고침 전(e24fea01a)은 ①②가 붉다 — 진단 런(같은 스크립트 · 기준 bin ↔ 고친 bin)이 증거.
# ★--fix(네트워크로 nlm 설치)는 넣지 않는다 — 흔들림 원인 · 「짧은 PATH --fix 뒤 봉인 0」 은 진단 5판(47488208681) 기록으로 갈음(한계).
#
# 부르는 곳: windows-build.yml 「T3-W」 스텝(이 빌드 설치본 + T3 init-pack 팩) · 진단 워크플로(공개 1.1.21 설치본 + bin 덮기).
# 인자: -Root <설치 루트(cys.exe·runtime\ 이 있는 곳)> -PackBin <팩 bin 폴더> [-SealPy <봉인 대조용 파이썬 · 기본 러너 python>]
# 종료: 0 = 단언 전부 통과 · 1 = 하나라도 실패(::error:: 로 지목) · 2 = 판정 불가(전제 결손 = 통과 아님)
param(
  [Parameter(Mandatory = $true)][string]$Root,
  [Parameter(Mandatory = $true)][string]$PackBin,
  [string]$SealPy = 'python'
)
$ErrorActionPreference = 'Stop'
$rt = Join-Path $Root 'runtime'
$PY = Join-Path $rt 'python\python.exe'
$SEAL = Join-Path $PSScriptRoot '..\..\..\cysjavis-pack\bin\javis_runtime_seal.py'
$man = @((Join-Path $Root 'runtime-manifest.json'), (Join-Path $Root 'resources\runtime-manifest.json')) | Where-Object { Test-Path $_ } | Select-Object -First 1
foreach ($need in @($PY, (Join-Path $PackBin 'javis_preflight.py'), (Join-Path $PackBin 'javis_select.py'), $SEAL)) {
  if (-not (Test-Path $need)) { Write-Host "::error title=win-firstday 판정 불가::전제 없음: $need"; exit 2 }
}
if (-not $man) { Write-Host "::error title=win-firstday 판정 불가::runtime-manifest.json 없음(루트 $Root)"; exit 2 }

$fails = New-Object System.Collections.Generic.List[string]
function Fail($m) { $script:fails.Add($m); Write-Host "::error title=win-firstday 짧은 PATH::$m" }

function Seal() {
  $env:PYTHONDONTWRITEBYTECODE = '1'
  $j = & $SealPy $SEAL verify --root $rt --manifest $man --json --max-list 20 2>&1 | Out-String
  Remove-Item Env:PYTHONDONTWRITEBYTECODE -ErrorAction SilentlyContinue
  try { return ($j | ConvertFrom-Json) } catch { Write-Host $j; return $null }
}

$s0 = Seal
if (-not $s0) { Write-Host "::error title=win-firstday 판정 불가::봉인 대조 출력이 JSON 아님(전)"; exit 2 }
Write-Host ("봉인(전) added={0} changed={1} missing={2}" -f $s0.counts.added, $s0.counts.changed, $s0.counts.missing)

# ── 짧은 PATH · cys 환경값 없음(이 스크립트 프로세스 안에서만 · 자식이 물려받음) ──
$savedPath = $env:PATH
Get-ChildItem Env: | Where-Object { $_.Name -match '^(CYS_|CMUX_)' -or $_.Name -in @('PYTHONDONTWRITEBYTECODE', 'PYTHONUTF8', 'PYTHONIOENCODING') } |
  ForEach-Object { Remove-Item ("Env:" + $_.Name) }
$env:PATH = "$env:WINDIR\System32;$env:WINDIR"
$work = Join-Path ([System.IO.Path]::GetTempPath()) ("wfd-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory $work | Out-Null
Push-Location $work
try {
  $shs = (Get-Command sh -All -ErrorAction SilentlyContinue).Source -join ';'
  $uvx = (Get-Command uvx -All -ErrorAction SilentlyContinue).Source -join ';'
  Write-Host "짧은 PATH = $env:PATH · sh=[$shs] · uvx=[$uvx]"
  if ($shs -or $uvx) { Write-Host "::error title=win-firstday 판정 불가::짧은 PATH 에 sh/uvx 가 보인다 — 재현 조건이 아니다"; exit 2 }

  # ① javis_select 자가 시험(-X utf8 = 출력 인코딩만 · 환경값 아님)
  $st = & $PY -X utf8 (Join-Path $PackBin 'javis_select.py') --self-test 2>&1 | Out-String
  $rc1 = $LASTEXITCODE
  Write-Host ("① javis_select --self-test rc={0} · {1}" -f $rc1, ($st -replace '\s+', ' '))
  if ($rc1 -ne 0) { Fail "① javis_select --self-test rc=$rc1(짧은 PATH 에서 자가 시험 실패 = C35 붉음)" }

  # ② preflight 보고 모드(수리 없음)
  $j = & $PY -X utf8 (Join-Path $PackBin 'javis_preflight.py') --json --only C35 --only C43 --only C20 2>$null | Out-String
  $pf = $null
  try { $pf = $j | ConvertFrom-Json } catch { }
  if (-not $pf) { Fail ("② preflight 출력이 JSON 아님: " + $j.Substring(0, [Math]::Min(400, $j.Length))) }
  else {
    $rows = @($pf.checks)
    foreach ($r in $rows) { Write-Host ("② {0} {1} — {2}" -f $r.status, $r.id, ($r.detail.ToString().Substring(0, [Math]::Min(160, $r.detail.ToString().Length)))) }
    $c35 = @($rows | Where-Object { $_.id -like 'C35*' })
    if ($c35.Count -eq 0) { Fail "② C35 행 없음" }
    foreach ($r in $c35) { if ($r.status -ne 'PASS') { Fail "② $($r.id) = $($r.status)(PASS 여야)" } }
    foreach ($id in @('C43.serena', 'C20.nlm-sot')) {
      $r = @($rows | Where-Object { $_.id -eq $id })
      if ($r.Count -eq 0) { Fail "② $id 행 없음" }
      elseif ($r[0].status -eq 'FAIL') { Fail "② $id = FAIL — $($r[0].detail)" }
    }
  }
} finally {
  Pop-Location
  $env:PATH = $savedPath
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}

# ③ 봉인(후)
$s1 = Seal
if (-not $s1) { Write-Host "::error title=win-firstday 판정 불가::봉인 대조 출력이 JSON 아님(후)"; exit 2 }
Write-Host ("봉인(후) added={0} changed={1} missing={2}" -f $s1.counts.added, $s1.counts.changed, $s1.counts.missing)
# 이 실행이 만든 어긋남만 본다(앞 스텝이 남긴 어긋남은 경고로만 · 그 스텝의 몫)
$k0 = @(@($s0.added) + @($s0.changed) + @($s0.missing) | Where-Object { $_ }) ; $k1 = @(@($s1.added) + @($s1.changed) + @($s1.missing) | Where-Object { $_ })
if ($k0.Count -gt 0) { Write-Host ("::warning title=win-firstday 봉인(전)::이 단계 전부터 어긋남 {0}건: {1}" -f $k0.Count, ($k0 -join ', ')) }
$new = @($k1 | Where-Object { $k0 -notcontains $_ })
if ($new.Count -gt 0 -or ($s1.counts.added + $s1.counts.changed + $s1.counts.missing) -gt ($s0.counts.added + $s0.counts.changed + $s0.counts.missing)) {
  Fail ("③ 이 실행 뒤 봉인 어긋남이 늘었다 — 전 added/changed/missing={0}/{1}/{2} · 후 {3}/{4}/{5} · 새 {6}" -f $s0.counts.added, $s0.counts.changed, $s0.counts.missing, $s1.counts.added, $s1.counts.changed, $s1.counts.missing, ($new -join ', '))
}

if ($fails.Count -gt 0) { Write-Host ("win-firstday 짧은 PATH 단언 실패 {0}건" -f $fails.Count); exit 1 }
Write-Host "OK: win-firstday 짧은 PATH — select 자가 시험 rc 0 · C35 PASS · C43·C20 FAIL 아님 · 봉인 0"
exit 0
