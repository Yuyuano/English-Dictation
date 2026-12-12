param([switch]$Reset)
$ErrorActionPreference = 'Stop'
$dataDir = Join-Path $env:APPDATA 'com.yuyuano.englishdictation'
$libDir = Join-Path $dataDir 'libraries'
if ($Reset) {
  Get-Process english-dictation -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 400
  if (Test-Path $libDir) { Remove-Item $libDir -Recurse -Force }
  foreach ($f in @('stats.db', 'stats.db-wal', 'stats.db-shm', 'settings.json', 'error.log')) {
    $p = Join-Path $dataDir $f
    if (Test-Path $p) { Remove-Item $p -Force }
  }
  if (Test-Path (Join-Path $dataDir 'tts-cache')) { Remove-Item (Join-Path $dataDir 'tts-cache') -Recurse -Force }
}
New-Item -ItemType Directory -Force -Path $libDir | Out-Null

$libraries = @{
  '日常短语' = @(
    @{ word = 'look forward to'; meaning = '期待；盼望' },
    @{ word = 'come up with'; meaning = '想出；提出' },
    @{ word = 'run out of'; meaning = '用完；耗尽' },
    @{ word = 'keep track of'; meaning = '记录；追踪' },
    @{ word = 'on behalf of'; meaning = '代表' },
    @{ word = 'in terms of'; meaning = '就……而言' },
    @{ word = 'make sense'; meaning = '讲得通；有道理' },
    @{ word = 'take into account'; meaning = '考虑到' },
    @{ word = 'as a result of'; meaning = '由于' },
    @{ word = 'get rid of'; meaning = '摆脱；去掉' }
  )
  '四级核心词' = @(
    @{ word = 'abandon'; meaning = '放弃' }, @{ word = 'absolute'; meaning = '绝对的' },
    @{ word = 'absorb'; meaning = '吸收' }, @{ word = 'abstract'; meaning = '抽象的' },
    @{ word = 'academic'; meaning = '学术的' }, @{ word = 'accelerate'; meaning = '加速' },
    @{ word = 'accompany'; meaning = '陪伴' }, @{ word = 'accomplish'; meaning = '完成' },
    @{ word = 'accurate'; meaning = '准确的' }, @{ word = 'achieve'; meaning = '实现' },
    @{ word = 'acquire'; meaning = '获得' }, @{ word = 'adapt'; meaning = '适应' },
    @{ word = 'adequate'; meaning = '充足的' }, @{ word = 'adjust'; meaning = '调整' },
    @{ word = 'admire'; meaning = '钦佩' }, @{ word = 'adopt'; meaning = '采用' },
    @{ word = 'advance'; meaning = '前进' }, @{ word = 'advantage'; meaning = '优势' },
    @{ word = 'affect'; meaning = '影响' }, @{ word = 'afford'; meaning = '负担得起' },
    @{ word = 'agency'; meaning = '机构' }, @{ word = 'aggressive'; meaning = '好斗的' },
    @{ word = 'agriculture'; meaning = '农业' }, @{ word = 'alternative'; meaning = '替代的' }
  )
  '雅思高频词' = @(
    @{ word = 'ambiguous'; meaning = '模棱两可的' }, @{ word = 'coherent'; meaning = '连贯的' },
    @{ word = 'controversial'; meaning = '有争议的' }, @{ word = 'deteriorate'; meaning = '恶化' },
    @{ word = 'detrimental'; meaning = '有害的' }, @{ word = 'empirical'; meaning = '经验的' },
    @{ word = 'exaggerate'; meaning = '夸大' }, @{ word = 'feasible'; meaning = '可行的' },
    @{ word = 'fundamental'; meaning = '根本的' }, @{ word = 'inevitable'; meaning = '不可避免的' },
    @{ word = 'legitimate'; meaning = '合法的' }, @{ word = 'mitigate'; meaning = '减轻' },
    @{ word = 'obsolete'; meaning = '过时的' }, @{ word = 'plausible'; meaning = '看似合理的' },
    @{ word = 'profound'; meaning = '深刻的' }, @{ word = 'vulnerable'; meaning = '脆弱的' }
  )
  '冒烟测试' = @(
    @{ word = 'hello'; meaning = '问候语' },
    @{ word = 'world'; meaning = '全世界' },
    @{ word = 'test'; meaning = '测验' }
  )
}
foreach ($name in $libraries.Keys) {
  $json = @{ words = $libraries[$name] } | ConvertTo-Json -Depth 5
  $utf8 = New-Object System.Text.UTF8Encoding($false)
  [System.IO.File]::WriteAllText((Join-Path $libDir "$name.json"), $json, $utf8)
}
Write-Host "seeded $($libraries.Count) libraries in $libDir"
Get-ChildItem $libDir | Select-Object Name, Length | Format-Table -AutoSize