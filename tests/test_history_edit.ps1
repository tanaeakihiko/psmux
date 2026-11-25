# show-history, insert-history and delete-history, psmux extensions that read
# and edit a pane's history by row number (#{history_first_line},
# #{history_end_line}); tmux has no command that edits a pane's history.
#
# A pwsh program in the pane prints 40 rows, then reads keys: "p" prints
# three more rows, "!" enters the alternate screen and "q" leaves it. Every
# case checks the numbers the edit must keep (rows from the edit point on and
# the screen), the rows as capture-pane -S - shows them, and that the screen
# itself never changes.
#
# Private USERPROFILE, PSMUX_DATA_DIR and config, a -L namespace; cleanup is
# `-L <ns> kill-server`. PSMUX_TEST_BIN or PSMUX_EXE picks the binary
# (defaults to target\release\psmux.exe).

$ErrorActionPreference = "Continue"
$PSMUX = if ($env:PSMUX_TEST_BIN) { $env:PSMUX_TEST_BIN } else { $env:PSMUX_EXE }
foreach ($name in @(Get-ChildItem Env: | Where-Object { $_.Name -like 'PSMUX_*' -or $_.Name -like 'TMUX*' } | ForEach-Object Name)) {
    Remove-Item "Env:$name"
}
# The panes run pwsh commands; SHELL would make psmux start them in bash.
Remove-Item Env:SHELL -EA SilentlyContinue
if (-not $PSMUX) { $PSMUX = (Resolve-Path "$PSScriptRoot\..\target\release\psmux.exe" -EA SilentlyContinue).Path }
if (-not $PSMUX) { Write-Error "psmux binary not found"; exit 1 }

$script:TestsPassed = 0
$script:TestsFailed = 0
function Write-Pass($msg) { Write-Host "  [PASS] $msg" -ForegroundColor Green; $script:TestsPassed++ }
function Write-Fail($msg) { Write-Host "  [FAIL] $msg" -ForegroundColor Red; $script:TestsFailed++ }
function Check($name, $got, $want) {
    if ("$got" -ceq "$want") { Write-Pass "$name = '$got'" } else { Write-Fail "$name expected '$want', got '$got'" }
}

$TempHome = Join-Path ([System.IO.Path]::GetTempPath()) ("psmux_hed_" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $TempHome | Out-Null
$env:USERPROFILE = $TempHome
$env:PSMUX_DATA_DIR = $TempHome
$env:PSMUX_NO_WARM = "1"
$env:PSMUX_CONFIG_FILE = Join-Path $TempHome "psmux.conf"
Set-Content -Path $env:PSMUX_CONFIG_FILE -Value "set -g history-limit 1000"

$App = Join-Path $TempHome 'hed_app.ps1'
Set-Content -Path $App -Encoding utf8 -Value @'
$e = [char]27
$o = [Console]::OpenStandardOutput()
function W([string]$s) { $b = [Text.Encoding]::UTF8.GetBytes($s); $o.Write($b, 0, $b.Length); $o.Flush() }
for ($i = 1; $i -le 40; $i++) { W "row $i`r`n" }
$more = 0
while ($true) {
    $k = [Console]::ReadKey($true)
    switch ($k.KeyChar) {
        'p' { for ($j = 0; $j -lt 3; $j++) { $more++; W "more $more`r`n" } }
        '!' { W "$e[?1049h$e[HALT SCREEN" }
        'q' { W "$e[?1049l" }
    }
}
'@

$NS = "hed_$PID"
function P { & $PSMUX -L $NS @args 2>&1 }
function Fmt($t, $f) { "$(P display -p -t $t $f | Select-Object -First 1)" }
function Numbers($t) { $a, $b = (Fmt $t '#{history_first_line} #{history_end_line}') -split ' '; [uint64]$a, [uint64]$b }
function Hist($t) { @(P show-history -t $t | ForEach-Object { $n, $x = "$_" -split "`t", 2; [pscustomobject]@{ N = [uint64]$n; T = $x } }) }
function NumberOf($t, $text) { (Hist $t | Where-Object { $_.T -ceq $text } | Select-Object -First 1).N }
function Screen($t) { (@(P capture-pane -p -t $t) | ForEach-Object { "$_".TrimEnd() }) -join '|' }
function NewWindow {
    P new-window -t s "pwsh -NoProfile -File `"$App`"" | Out-Null
    Start-Sleep -Milliseconds 3500
    return (Fmt s '#{pane_id}')
}

P new-session -d -s s -x 80 -y 10 | Out-Null
Start-Sleep -Milliseconds 2500

Write-Host "`n=== numbers and show-history ===" -ForegroundColor Cyan
$t = NewWindow
$first, $end = Numbers $t
Check "history_end_line - history_first_line = history_size" ($end - $first) (Fmt $t '#{history_size}')
$h = Hist $t
Check "show-history prints every history row" $h.Count (Fmt $t '#{history_size}')
Check "the oldest row is row 1 at history_first_line" "$($h[0].N) $($h[0].T)" "$first row 1"
$some = @(P show-history -t $t -S ($first + 2) -E ($first + 3))
Check "-S and -E pick rows by number" ($some -join '|') "$($first + 2)`trow 3|$($first + 3)`trow 4"
Check "a range past the history is cut to it" @(P show-history -t $t -S ($end - 1) -E ($end + 99)).Count 1

Write-Host "`n=== insert-history ===" -ForegroundColor Cyan
$screen = Screen $t
P set-buffer -b one "inserted A`ninserted B" | Out-Null
P insert-history -t $t -b one -l $end | Out-Null
$f2, $e2 = Numbers $t
Check "at the end: the screen's top keeps its number" $e2 $end
Check "at the end: the older rows move by the rows put in" ($first - $f2) 2
Check "at the end: the rows are the last two" ((Hist $t | Select-Object -Last 2 | ForEach-Object T) -join '|') 'inserted A|inserted B'
Check "capture-pane -S - shows them above the screen" ((@(P capture-pane -p -S - -t $t) | ForEach-Object { "$_".TrimEnd() }) -join '|').Contains("inserted A|inserted B|$((($screen -split '\|')[0]))") 'True'
$row5 = NumberOf $t 'row 5'
P set-buffer -b mid "before row 5" | Out-Null
P insert-history -t $t -b mid -l $row5 | Out-Null
Check "in the middle: row 5 keeps its number" (NumberOf $t 'row 5') $row5
Check "in the middle: the new row is just before it" (NumberOf $t 'before row 5') ($row5 - 1)
Check "the screen is untouched" (Screen $t) $screen

Write-Host "`n=== replace and delete ===" -ForegroundColor Cyan
$row7 = NumberOf $t 'row 7'
P set-buffer -b rep "ROW 7" | Out-Null
P insert-history -t $t -b rep -d 1 -l $row7 | Out-Null
Check "-d replaces: ROW 7 has row 7's number" (NumberOf $t 'ROW 7') $row7
Check "-d replaces: row 7 is gone" ([string](NumberOf $t 'row 7')) ''
$row9 = NumberOf $t 'row 9'
$row11 = NumberOf $t 'row 11'
P delete-history -t $t -l $row9 -n 2 | Out-Null
Check "delete-history -n 2 removes row 9 and row 10" "$([string](NumberOf $t 'row 9'))$([string](NumberOf $t 'row 10'))" ''
Check "delete-history keeps row 11's number" (NumberOf $t 'row 11') $row11
Check "the screen is still untouched" (Screen $t) $screen

Write-Host "`n=== colours ===" -ForegroundColor Cyan
$e = [char]27
P set-buffer -b red "$e[31mred$e[m plain" | Out-Null
$f3, $e3 = Numbers $t
P insert-history -t $t -b red -l $e3 | Out-Null
$styled = "$(P show-history -e -t $t -S ($e3 - 1) -E ($e3 - 1))"
Check "show-history -e shows the inserted SGR" ($styled.Contains("31mred")) 'True'
Check "capture-pane -e shows it too" ((@(P capture-pane -e -p -S - -t $t) -join "`n").Contains("31mred")) 'True'

Write-Host "`n=== output after an edit ===" -ForegroundColor Cyan
P send-keys -t $t -l 'p' | Out-Null
Start-Sleep -Milliseconds 1200
$h = Hist $t | ForEach-Object T
$at = [array]::IndexOf($h, 'red plain')
Check "new output scrolls in after the inserted rows" ($at -ge 0 -and $at -lt [array]::IndexOf($h, 'row 33')) 'True'
Check "the screen shows the new rows" ((Screen $t).Contains('more 3')) 'True'

Write-Host "`n=== errors ===" -ForegroundColor Cyan
$f4, $e4 = Numbers $t
$out = "$(P insert-history -t $t -b one -l ($f4 - 1))"; $code = $LASTEXITCODE
Check "a line before the history: exit 1" $code 1
Check "a line before the history: the message" ($out -match 'line out of range') 'True'
$out = "$(P insert-history -t $t -b nosuch -l $e4)"
Check "a missing buffer: the message" ($out -match 'no buffer nosuch') 'True'
$out = "$(P delete-history -t $t)"; $code = $LASTEXITCODE
Check "no -l: exit 1" $code 1
Check "nothing changed" ((Numbers $t) -join ' ') "$f4 $e4"

Write-Host "`n=== -t, copy mode, alternate screen, history-limit ===" -ForegroundColor Cyan
$other = NewWindow
P select-window -t s:1 | Out-Null
$of, $oe = Numbers $other
P set-buffer -b tt "to the other pane" | Out-Null
P insert-history -t $other -b tt -l $oe | Out-Null
Check "-t edits the pane it names" (NumberOf $other 'to the other pane') ($oe - 1)
Check "and not the active one" ([string](NumberOf $t 'to the other pane')) ''
P copy-mode -t $t | Out-Null
$f5, $e5 = Numbers $t
P set-buffer -b cm "in copy mode" | Out-Null
P insert-history -t $t -b cm -l $e5 | Out-Null
Check "copy mode stays up" (Fmt $t '#{pane_in_mode}') 1
P send-keys -t $t -X cancel | Out-Null
Start-Sleep -Milliseconds 500
Check "after copy mode the row is there" (NumberOf $t 'in copy mode') ($e5 - 1)
P send-keys -t $t -l '!' | Out-Null
Start-Sleep -Milliseconds 800
$f6, $e6 = Numbers $t
P set-buffer -b alt "while on the alternate screen" | Out-Null
P insert-history -t $t -b alt -l $e6 | Out-Null
Check "on the alternate screen it stays there" (Fmt $t '#{alternate_on}') 1
Check "and its screen is untouched" ((Screen $t).StartsWith('ALT SCREEN')) 'True'
P send-keys -t $t -l 'q' | Out-Null
Start-Sleep -Milliseconds 800
Check "the normal screen's history has the row" ([string](NumberOf $t 'while on the alternate screen') -ne '') 'True'
$lines = (1..1200 | ForEach-Object { "bulk $_" }) -join "`n"
P set-buffer -b bulk $lines | Out-Null
$f7, $e7 = Numbers $t
P insert-history -t $t -b bulk -l $e7 | Out-Null
Check "history-limit holds" (Fmt $t '#{history_size}') 1000
Check "the newest inserted row is last" ((Hist $t | Select-Object -Last 1).T) 'bulk 1200'

P kill-server | Out-Null
Start-Sleep -Milliseconds 500
Remove-Item -Recurse -Force $TempHome -EA SilentlyContinue

Write-Host "`nResults: $($script:TestsPassed) passed, $($script:TestsFailed) failed"
exit $script:TestsFailed
