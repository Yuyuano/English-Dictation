# End-to-end smoke test + real-window screenshots for English Dictation.
# Drives the real exe through CDP (WebView2 remote debugging), verifies domain
# behaviour and persistence, and captures screenshots of the whole window
# (including title bar and OS material).
#
# Usage:
#   pwsh -File scripts\smoke-test.ps1                     # scratch output
#   pwsh -File scripts\smoke-test.ps1 -OutDir docs\screenshots
param(
  [string]$OutDir = 'screenshots\run',
  [switch]$SkipScreens,
  [switch]$KeepData,
  [string]$Python = 'python'
)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
. .\scripts\cdp-client.ps1

$exe = (Resolve-Path 'src-tauri\target\release\english-dictation.exe').Path
$dataDir = Join-Path $env:APPDATA 'com.yuyuano.englishdictation'
$python = $Python
if (-not (Get-Command $python -ErrorAction SilentlyContinue)) {
  if (Get-Command py -ErrorAction SilentlyContinue) { $python = 'py' } else { throw 'Python 3 is required for the stats DB checks (pass -Python <path>)' }
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

$script:checks = [System.Collections.Generic.List[object]]::new()
function Check([string]$name, [bool]$ok, [string]$detail = '') {
  $script:checks.Add([pscustomobject]@{ Name = $name; Ok = $ok; Detail = $detail })
  $mark = if ($ok) { 'PASS' } else { 'FAIL' }
  Write-Host ("[{0}] {1}{2}" -f $mark, $name, $(if ($detail) { " — $detail" } else { '' }))
}

function Stop-App {
  Get-Process english-dictation -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 500
}

function Start-App {
  param([switch]$WithCdp)
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = if ($WithCdp) { '--remote-debugging-port=9222 --force-renderer-accessibility' } else { $null }
  Start-Process -FilePath $exe | Out-Null
  for ($i = 0; $i -lt 40; $i++) {
    Start-Sleep -Milliseconds 250
    $proc = Get-Process english-dictation -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    if ($proc) { Start-Sleep -Milliseconds 900; return $proc }
  }
  throw 'app window did not appear'
}

$appSessions = @()
function New-CdpSession {
  $s = Connect-Cdp
  $script:cdp = $s
  return $s
}

function Js([string]$expr, [int]$timeoutSec = 30) { return Invoke-Js $script:cdp $expr $timeoutSec }
function Click-Text([string]$text) {
  return Js ("(()=>{const els=[...document.querySelectorAll('button,a')];const el=els.find(b=>b.innerText.trim().includes('" + $text + "'));if(!el)throw new Error('button not found: " + $text + "');el.click();return el.innerText.trim().replace(/\n/g,'/');})()")
}
function Set-Input([string]$value) {
  return Js ("(()=>{const el=document.querySelector('input[aria-label=""拼写输入""]');if(!el)throw new Error('spell input not found');const setter=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set;setter.call(el," + (ConvertTo-Json $value) + ");el.dispatchEvent(new Event('input',{bubbles:true}));return el.value;})()")
}
function Body { return ((Js 'document.body.innerText') -replace "`n", ' | ') }
function Wait-Until([string]$expr, [string]$desc, [int]$timeoutSec = 20) {
  $deadline = (Get-Date).AddSeconds($timeoutSec)
  while ((Get-Date) -lt $deadline) {
    try { if (Js $expr 5) { return $true } } catch {}
    Start-Sleep -Milliseconds 150
  }
  throw "timeout waiting for: $desc"
}
function Invoke-Tauri([string]$command, $args = $null) {
  $payload = if ($null -eq $args) { 'undefined' } else { ConvertTo-Json $args -Compress -Depth 10 }
  return Js ("window.__TAURI_INTERNALS__.invoke('" + $command + "', " + $payload + ")")
}
function Capture([string]$name) {
  if ($SkipScreens) { return }
  $proc = Get-AppWindow
  $path = Join-Path $OutDir $name
  # Windows 11 windows have ~8px invisible resize borders / shadow margins in
  # GetWindowRect; crop them so docs screenshots show the real window content.
  Save-WindowScreenshot -Handle $proc.MainWindowHandle -Path $path -Inset 8 | Out-Null
  Write-Host "  screenshot: $name"
}

function Start-Backdrop {
  $script:backdrop = Start-Process -FilePath 'pwsh' -ArgumentList @('-NoProfile', '-File', (Join-Path $PSScriptRoot 'scene-helper.ps1'), '-Mode', 'backdrop') -PassThru -WindowStyle Hidden
  Start-Sleep -Milliseconds 1500
}
function Stop-Backdrop {
  if ($script:backdrop) { $script:backdrop.Kill(); $script:backdrop = $null }
}
function Start-FocusHelper {
  $script:focusHelper = Start-Process -FilePath 'pwsh' -ArgumentList @('-NoProfile', '-File', (Join-Path $PSScriptRoot 'scene-helper.ps1'), '-Mode', 'focus') -PassThru -WindowStyle Hidden
  Start-Sleep -Milliseconds 1200
}
function Stop-FocusHelper {
  if ($script:focusHelper) { $script:focusHelper.Kill(); $script:focusHelper = $null }
}

# --------------------------------------------------------------------------
# 1. seed a clean dataset
# --------------------------------------------------------------------------
Write-Host "`n=== seed data ==="
Stop-App
& .\scripts\seed-data.ps1 -Reset | Out-Host
& $python .\scripts\seed-stats.py $dataDir | Out-Host
$settingsPath = Join-Path $dataDir 'settings.json'
$settings = @{
  tts_rate            = 130
  tts_volume          = 0.9
  tts_repeat          = 1
  tts_voice           = $null
  auto_next_delay_ms  = 500
  show_meaning        = $true
  theme               = 'light'
  acrylic             = $true
  reduce_motion       = $false
  tts_engine          = 'microsoft'
  tts_online_voice    = $null
  tts_custom_url      = $null
}
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($settingsPath, ($settings | ConvertTo-Json), $utf8NoBom)

# --------------------------------------------------------------------------
# 2. launch + bootstrap assertions
# --------------------------------------------------------------------------
Write-Host "`n=== launch ==="
Start-Backdrop
$proc = Start-App -WithCdp
New-CdpSession | Out-Null
Check 'app launches and window is visible' ($proc.MainWindowHandle -ne 0)
Wait-Until 'document.documentElement.dataset.theme === "light"' 'light theme applied'
Check 'light theme is the default' ((Js 'document.documentElement.dataset.theme') -eq 'light')

$bootstrap = Invoke-Tauri 'get_bootstrap'
Check 'bootstrap returns 4 libraries' (@($bootstrap.libraries).Count -eq 4) "count=$(@($bootstrap.libraries).Count)"
Check 'settings default tts engine = microsoft' ($bootstrap.settings.ttsEngine -eq 'microsoft') "engine=$($bootstrap.settings.ttsEngine)"
Check 'settings default theme = light' ($bootstrap.settings.theme -eq 'light') "theme=$($bootstrap.settings.theme)"
Wait-Until 'window.__TAURI_INTERNALS__.invoke("get_tts_status").then(s=>s.available===true||s.fallback===true)' 'tts engine ready' 30
$ttsStatus = Invoke-Tauri 'get_tts_status'
Check 'tts status available' ([bool]$ttsStatus.available) "engine=$($ttsStatus.engine) kind=$($ttsStatus.kind) fallback=$($ttsStatus.fallback)"
Check 'tts active engine is microsoft (or reported fallback)' (($ttsStatus.kind -eq 'microsoft') -or [bool]$ttsStatus.fallback) "kind=$($ttsStatus.kind)"
Check 'tts voices are listed' (@($ttsStatus.voices).Count -gt 0) "voices=$(@($ttsStatus.voices).Count)"

# --------------------------------------------------------------------------
# 3. library page screenshot (rich list)
# --------------------------------------------------------------------------
Write-Host "`n=== library page ==="
Click-Text '四级核心词' | Out-Null
Start-Sleep -Milliseconds 500
Check 'library page lists 24 words' ((Body) -match '24 个单词')
Capture 'library.png'

# focus / unfocus pair on the same page
Start-FocusHelper
Wait-Until 'document.documentElement.dataset.focused === "false"' 'window focus lost'
Check 'unfocused state is reflected in the DOM' ((Js 'document.documentElement.dataset.focused') -eq 'false')
Capture 'window-unfocused.png'
Stop-FocusHelper
$appProc = Get-AppWindow
[WindowTools]::SetForegroundWindow($appProc.MainWindowHandle) | Out-Null
Wait-Until 'document.documentElement.dataset.focused === "true"' 'window focus restored' 10
Check 'focused state is restored' ((Js 'document.documentElement.dataset.focused') -eq 'true')
Capture 'window-focused.png'

# --------------------------------------------------------------------------
# 4. dictation round on 日常短语: 8 correct, 1 wrong, 1 skip
# --------------------------------------------------------------------------
Write-Host "`n=== dictation round ==="
Click-Text '日常短语' | Out-Null
Start-Sleep -Milliseconds 400
Click-Text '全选可见' | Out-Null
Start-Sleep -Milliseconds 300
Click-Text '开始听写' | Out-Null
Wait-Until 'document.body.innerText.includes("第 1 / 10 题")' 'first question'

# TTS should be speaking (or at least reach the ready state) right after a question starts
$toneSeen = ''
for ($i = 0; $i -lt 40; $i++) {
  $tone = Js 'document.querySelector(".dictation-card__speech")?.dataset.state || ""'
  if ($tone -eq 'speaking') { $toneSeen = 'speaking'; break }
  Start-Sleep -Milliseconds 250
}
Check 'tts reaches speaking state on a new question' ($toneSeen -eq 'speaking')

Capture 'dictation.png'

$meaningToWord = @{}
foreach ($pair in @(
    @('期待；盼望', 'look forward to'), @('想出；提出', 'come up with'), @('用完；耗尽', 'run out of'),
    @('记录；追踪', 'keep track of'), @('代表', 'on behalf of'), @('就……而言', 'in terms of'),
    @('讲得通；有道理', 'make sense'), @('考虑到', 'take into account'), @('由于', 'as a result of'),
    @('摆脱；去掉', 'get rid of'))) { $meaningToWord[$pair[0]] = $pair[1] }
$meaningsJson = ConvertTo-Json @($meaningToWord.Keys) -Compress

function Get-CurrentQuestion {
  $info = Js '(()=>{const m=document.body.innerText.match(/第\s*(\d+)\s*\/\s*(\d+)\s*题/);return m?{index:+m[1],total:+m[2]}:null;})()'
  $meanings = $meaningsJson
  $meaning = Js ("(()=>{const ms=" + $meanings + ";const els=[...document.querySelectorAll('.dictation-page *')].filter(e=>e.children.length===0);const hit=els.map(e=>e.textContent.trim()).find(t=>ms.includes(t));return hit||'';})()")
  return [pscustomobject]@{ Index = $info.index; Total = $info.total; Meaning = $meaning; Word = $meaningToWord[$meaning] }
}

$questionsAnswered = 0
for ($q = 1; $q -le 10; $q++) {
  Wait-Until ("document.body.innerText.includes('第 " + $q + " / 10 题')") "question $q" 15
  $current = Get-CurrentQuestion
  if (-not $current.Word) { throw "unknown meaning at question $q : $($current.Meaning)" }
  if ($q -le 8) {
    Set-Input $current.Word | Out-Null
    Start-Sleep -Milliseconds 120
    Click-Text '提交' | Out-Null
    Wait-Until 'document.body.innerText.includes("正确")' "feedback for question $q" 10
    $questionsAnswered++
  } elseif ($q -eq 9) {
    Set-Input 'zzzz' | Out-Null
    Start-Sleep -Milliseconds 120
    Click-Text '提交' | Out-Null
    Wait-Until 'document.body.innerText.includes("正确答案")' 'wrong answer feedback' 10
    Click-Text '跳过' | Out-Null
    $questionsAnswered++
  } else {
    Click-Text '跳过' | Out-Null
    $questionsAnswered++
  }
}
Check 'answered all 10 questions' ($questionsAnswered -eq 10)

# result screen
Wait-Until 'document.body.innerText.includes("本轮完成") || document.body.innerText.includes("提前结束")' 'result screen' 20
Check 'result screen shows 8 correct' ((Body) -match '80') "result body: $((Body).Substring(0, [Math]::Min(400, (Body).Length)))"
Check 'result screen lists wrong words' ((Body) -match '错词回顾')
Capture 'result.png'

# wrong-word retry
Click-Text '错词重练' | Out-Null
Wait-Until 'document.body.innerText.includes("第 1 / 2 题")' 'wrong-word retry round' 15
Check 'wrong-word retry starts a 2-word round' ((Body) -match '第 1 / 2 题')
Capture 'retry.png'
Click-Text '结束本轮' | Out-Null
Wait-Until '!!document.querySelector("[role=dialog]")' 'end-round confirm dialog' 10
Click-Text '结束并查看结果' | Out-Null
Wait-Until 'document.body.innerText.includes("本轮完成") || document.body.innerText.includes("提前结束")' 'retry result screen' 15
Click-Text '返回词库' | Out-Null
Wait-Until 'document.body.innerText.includes("全部词库")' 'back to library' 15

# --------------------------------------------------------------------------
# 5. stats page
# --------------------------------------------------------------------------
Write-Host "`n=== stats page ==="
Click-Text '统计' | Out-Null
Wait-Until '!!document.querySelector("#stats-library")' 'stats page'
Js '(()=>{const s=document.querySelector("#stats-library");s.value="四级核心词";s.dispatchEvent(new Event("change",{bubbles:true}));return s.value;})()' | Out-Null
Wait-Until 'document.body.innerText.includes("薄弱词重练")' 'stats loaded' 15
Start-Sleep -Milliseconds 500
Check 'stats page renders word rows' ((Body) -match 'abandon')
Capture 'stats.png'

# --------------------------------------------------------------------------
# 6. settings: TTS engine UI + persistence
# --------------------------------------------------------------------------
Write-Host "`n=== settings page ==="
Click-Text '设置' | Out-Null
Wait-Until 'document.body.innerText.includes("语音")' 'settings page'
Start-Sleep -Milliseconds 400
$engineText = Js 'document.body.innerText'
Check 'settings shows online TTS engine options' (($engineText -match '微软在线语音') -and ($engineText -match '谷歌在线语音') -and ($engineText -match '自定义在线语音') -and ($engineText -match 'Windows 离线语音'))
Check 'settings shows online voice picker' (($engineText -match '在线音色') -or ($engineText -match '发音人'))
Capture 'settings.png'

# change rate + engine through the real UI
$changed = Js @'
(() => {
  const rate = document.querySelector('input[aria-label="语速"]');
  if (!rate) return 'no rate slider';
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
  setter.call(rate, '160');
  rate.dispatchEvent(new Event('input', { bubbles: true }));
  return rate.value;
})()
'@
Check 'speech rate slider accepts 160' ("$changed" -eq '160') "value=$changed"
Start-Sleep -Milliseconds 1200
$saved = Get-Content $settingsPath -Raw | ConvertFrom-Json
Check 'settings.json persisted tts_rate=160' ($saved.tts_rate -eq 160) "tts_rate=$($saved.tts_rate)"
$savedEngine = "$($saved.tts_engine)"
Check 'settings.json keeps tts_engine' ([bool]$savedEngine) "tts_engine=$savedEngine"

# switch to another engine and back, verifying the worker reports it
$switched = Js @'
(() => {
  const sel = document.querySelector('select[aria-label="语音引擎"]');
  if (!sel) return 'no engine select';
  sel.value = 'google';
  sel.dispatchEvent(new Event('change', { bubbles: true }));
  return sel.value;
})()
'@
Check 'engine select accepts google' ("$switched" -eq 'google') "value=$switched"
Wait-Until 'window.__TAURI_INTERNALS__.invoke("get_tts_status").then(s=>s.kind==="google"||s.fallback===true)' 'google engine resolved or fallback' 30
$afterSwitch = Invoke-Tauri 'get_tts_status'
Check 'switching to google engine is reflected (or falls back)' (($afterSwitch.kind -eq 'google') -or [bool]$afterSwitch.fallback) "kind=$($afterSwitch.kind) fallback=$($afterSwitch.fallback)"
Js @'
(() => {
  const sel = document.querySelector('select[aria-label="语音引擎"]');
  sel.value = 'microsoft';
  sel.dispatchEvent(new Event('change', { bubbles: true }));
  return sel.value;
})()
'@ | Out-Null
Wait-Until 'window.__TAURI_INTERNALS__.invoke("get_tts_status").then(s=>s.kind==="microsoft"||s.fallback===true)' 'microsoft engine restored or fallback' 30
$backToMs = Invoke-Tauri 'get_tts_status'
Check 'switching back to microsoft engine works' (($backToMs.kind -eq 'microsoft') -or [bool]$backToMs.fallback) "kind=$($backToMs.kind) fallback=$($backToMs.fallback)"

# backend rejects an invalid custom URL template (structured error, no silent save)
$invalidSave = Js @'
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const current = await invoke('get_settings');
  const next = { ...current, ttsEngine: 'custom', ttsCustomUrl: 'not-a-url' };
  try { await invoke('save_settings', { settings: next }); return 'accepted'; }
  catch (error) { return (error && error.code) ? error.code : String(error); }
})()
'@
Check 'invalid custom URL is rejected with a structured error' ($invalidSave -ne 'accepted') "result=$invalidSave"

# speech test via the real UI button
Js '(()=>{const b=[...document.querySelectorAll("button")].find(x=>x.innerText.includes("试听"));b.click();return true;})()' | Out-Null
$heard = ''
for ($i = 0; $i -lt 80; $i++) {
  $state = Js 'document.querySelector(".dictation-card__speech")?.dataset.state || document.querySelector(".titlebar__status-dot")?.dataset.tone || ""'
  if ($state -eq 'speaking' -or $state -eq 'accent') { $heard = $state; break }
  Start-Sleep -Milliseconds 250
}
Check 'tts test button triggers playback' ($heard -ne '') "state=$heard"

Close-Cdp
Stop-App

# --------------------------------------------------------------------------
# 7. restart and verify persisted settings
# --------------------------------------------------------------------------
Write-Host "`n=== restart ==="
Start-Backdrop
$proc = Start-App -WithCdp
New-CdpSession | Out-Null
$bootstrap2 = Invoke-Tauri 'get_bootstrap'
Check 'restart keeps ttsRate=160 from settings.json' ($bootstrap2.settings.ttsRate -eq 160) "ttsRate=$($bootstrap2.settings.ttsRate)"
Check 'restart keeps microsoft engine' ($bootstrap2.settings.ttsEngine -eq 'microsoft') "ttsEngine=$($bootstrap2.settings.ttsEngine)"
Check 'restart keeps light theme' ($bootstrap2.settings.theme -eq 'light') "theme=$($bootstrap2.settings.theme)"

# leave the profile in product defaults after the test
$restored = Js @'
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const current = await invoke('get_settings');
  const next = { ...current, ttsRate: 130, ttsVolume: 0.9, ttsRepeat: 2, ttsEngine: 'microsoft', theme: 'light' };
  const saved = await invoke('save_settings', { settings: next });
  return saved.ttsRate + '|' + saved.ttsEngine + '|' + saved.theme;
})()
'@
Check 'settings restored to product defaults after test' ("$restored" -eq '130|microsoft|light') "restored=$restored"
Start-Sleep -Milliseconds 600
Close-Cdp
Stop-App
Stop-FocusHelper
Stop-Backdrop

# --------------------------------------------------------------------------
# 8. storage-side verification
# --------------------------------------------------------------------------
Write-Host "`n=== storage checks ==="
$ttsCache = Join-Path $dataDir 'tts-cache'
$cached = @(Get-ChildItem $ttsCache -File -ErrorAction SilentlyContinue)
Check 'tts cache contains synthesized audio' ($cached.Count -gt 0) "files=$($cached.Count) ($(@($cached | Select-Object -First 3 -ExpandProperty Name) -join ', '))"
$errorLog = Join-Path $dataDir 'error.log'
Check 'no error.log written' (-not (Test-Path $errorLog))

$dbCheck = & $python -c @"
import sqlite3, sys, json
db = sqlite3.connect(r'$($dataDir)\stats.db')
rows = db.execute('SELECT lib_name, word, correct, total FROM record ORDER BY lib_name, word').fetchall()
attempts = db.execute('SELECT COUNT(*) FROM attempt').fetchone()[0]
round_rows = [r for r in rows if r[0] == '日常短语']
correct_sum = sum(r[2] for r in round_rows)
total_sum = sum(r[3] for r in round_rows)
print(json.dumps({'round_rows': len(round_rows), 'correct': correct_sum, 'total': total_sum, 'attempts': attempts}, ensure_ascii=False))
"@
$dbStats = $dbCheck | ConvertFrom-Json
Check 'stats.db has per-word records for the started library' ($dbStats.round_rows -ge 8) "rows=$($dbStats.round_rows)"
Write-Host "  record rows: $($dbStats.round_rows), correct$($dbStats.correct)/$($dbStats.total), attempts=$($dbStats.attempts)"

# settings.json final state
$finalSettings = Get-Content $settingsPath -Raw | ConvertFrom-Json
Check 'settings.json is valid JSON with engine field' ($finalSettings.tts_engine -eq 'microsoft') "engine=$($finalSettings.tts_engine) rate=$($finalSettings.tts_rate) theme=$($finalSettings.theme)"

# --------------------------------------------------------------------------
# summary
# --------------------------------------------------------------------------
$failed = @($script:checks | Where-Object { -not $_.Ok })
Write-Host "`n=== summary: $((@($script:checks)).Count - $failed.Count)/$(@($script:checks).Count) checks passed ==="
if ($failed.Count -gt 0) {
  $failed | ForEach-Object { Write-Host ("FAILED: {0} — {1}" -f $_.Name, $_.Detail) }
  exit 1
}
Write-Host "ALL CHECKS PASSED"
exit 0