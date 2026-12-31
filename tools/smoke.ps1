# Plays a short fake match: writes the files that the TFT client would write,
# draws the parts of the screen that are read, and checks that the program
# notices everything by itself. Measures the processor time on the way.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "smoke")
$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$logs = Join-Path $Out "logs"
New-Item -ItemType Directory -Force $logs | Out-Null
$trace = Join-Path $Out "trace.jsonl"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Native {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct Mode {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device;
    public short Spec, Driver, Size, Extra; public int Fields, X, Y, Orientation, FixedOutput;
    public short Color, Duplex, YResolution, TTOption, Collate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form;
    public short LogPixels; public int Bits, Width, Height, Flags, Frequency, A, B, C, D, E, F, G, H;
  }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string device, int which, ref Mode mode);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref Mode mode, int flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string type, string title);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint flags, int x, int y, uint data, IntPtr extra);
  [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
  public static void Click(int x, int y) {
    SetCursorPos(x, y); mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero);
  }
  public static void Drag(int x, int y, int toX, int toY) {
    SetCursorPos(x, y); mouse_event(2, 0, 0, 0, IntPtr.Zero); System.Threading.Thread.Sleep(200);
    SetCursorPos(toX, toY); System.Threading.Thread.Sleep(200); mouse_event(4, 0, 0, 0, IntPtr.Zero);
  }
  public static void Press(byte key) { keybd_event(key, 0, 0, IntPtr.Zero); keybd_event(key, 0, 2, IntPtr.Zero); }
  public static int Resize(int width, int height) {
    var mode = new Mode(); mode.Size = (short)Marshal.SizeOf(mode);
    EnumDisplaySettingsW(null, -1, ref mode);
    mode.Width = width; mode.Height = height; mode.Fields = 0x180000;
    return ChangeDisplaySettingsW(ref mode, 0);
  }
}
"@
[void][Native]::SetProcessDPIAware()
if ($env:CI) { "Change to 1920 x 1080: $([Native]::Resize(1920, 1080)) (0 is success)" }
$secretName = "Secret Player"; $secretId = "secret-puuid-0123456789"

function Wait-Pumping([int]$Milliseconds) {
    $until = [DateTime]::Now.AddMilliseconds($Milliseconds)
    while ([DateTime]::Now -lt $until) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 15 }
}
function Write-Log([string[]]$Lines) {
    $stamp = [DateTime]::UtcNow.ToString("yyyy.MM.dd-HH.mm.ss:fff")
    $text = ($Lines | ForEach-Object { "[$stamp][  1]$_`r`n" }) -join ""
    $file = [IO.File]::Open((Join-Path $logs "TFT.log"), "Append", "Write", "ReadWrite, Delete")
    $bytes = [Text.Encoding]::UTF8.GetBytes($text); $file.Write($bytes, 0, $bytes.Length); $file.Dispose()
}
function Write-Stats([int]$Hp, [string[]]$Units) {
    $piece = { param($id) @{ championName = $id; starLevel = 2; itemNames = @("DA_AdaptiveHelm"); price = 1 } }
    $me = @{ PUUID = $secretId; riotIdGameName = $secretName; riotIdTagLine = "TEST"; health = $Hp; ffaStanding = 1; boardPieces = @($Units | ForEach-Object { & $piece $_ }) }
    $others = 1..7 | ForEach-Object { @{ PUUID = "other-$_"; riotIdGameName = "Other $_"; riotIdTagLine = "TEST"; health = 11; ffaStanding = $_ + 1; boardPieces = @(& $piece "DA_Vi19") } }
    @{ gameId = 77; queueId = 1220; statsBlock = @{ players = @($others) + $me } } | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $logs "TFTEoGStats.json") -Encoding utf8
}
function Get-State { if (Test-Path $trace) { Get-Content $trace -Tail 1 | ConvertFrom-Json } }
$failed = @()
function Expect([string]$What, [scriptblock]$Check, [int]$Seconds = 8) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        $state = Get-State
        if ($state -and (& $Check $state)) { "OK    {0}: after {1:N1} s" -f $What, $watch.Elapsed.TotalSeconds; return }
        Wait-Pumping 50
    }
    "FAIL  ${What}: $(Get-State | ConvertTo-Json -Compress)"
    $script:failed += $What
}
function Measure-Cpu([string]$What, [int]$Seconds, [scriptblock]$EverySecond = {}) {
    $process.Refresh(); $before = $process.TotalProcessorTime.TotalMilliseconds
    $watch = [Diagnostics.Stopwatch]::StartNew()
    for ($second = 0; $second -lt $Seconds; $second++) {
        & $EverySecond $second
        Wait-Pumping ([Math]::Max(0, ($second + 1) * 1000 - $watch.ElapsedMilliseconds))
    }
    $process.Refresh()
    $percent = ($process.TotalProcessorTime.TotalMilliseconds - $before) / $watch.ElapsedMilliseconds * 100
    "CPU   {0}: {1:N2}% of one core" -f $What, $percent | Tee-Object -Variable line | Out-Host
    $script:costs += $line
}
$costs = @()
# The way a player closes it: that also writes the report.
function Close-Program([string]$When) {
    # A plain $null would become an empty title and find nothing.
    $window = [Native]::FindWindowW("TftLiveOverlay", [NullString]::Value)
    if ($window -eq [IntPtr]::Zero) { throw "The overlay's window was not found" }
    [void][Native]::PostMessageW($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    if ($process.WaitForExit(5000)) { "OK    closed {0}: after {1:N1} s" -f $When, $watch.Elapsed.TotalSeconds; return }
    "FAIL  not closed ${When}: $($process.Threads | ForEach-Object { "$($_.ThreadState) $($_.WaitReason)" })"
    $script:failed += "did not close $When"
    Stop-Process $process; $process.WaitForExit()
}

Write-Log "Log file open", "RGIOPIdentity: Received an updated game name/tag line: $secretName#TEST", "LogTFT: Entering LobbyState[ETFTLobbyState::Frontend]"
# A chosen comp, and a fresh but empty list of comps, so that nothing is downloaded.
$beside = Split-Path $Exe
$data = Join-Path $beside "tft-live-dane"; New-Item -ItemType Directory -Force $data | Out-Null
$academy = Join-Path $data "kompozycje.json"
@{ set = 19; fetched = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds(); comps = @() } | ConvertTo-Json | Set-Content $academy
@{ comp = "BunnyMuffins/Kai'Sa Draven Reroll"; asked = @("DA_Tibbers19") } | ConvertTo-Json | Set-Content (Join-Path $beside "tft-live-ustawienia.json")
function Test-Drawing([string]$Title) {
    $window = [Native]::FindWindowW([NullString]::Value, $Title)
    $window -ne [IntPtr]::Zero -and [Native]::IsWindowVisible($window)
}
function Save-Screen([string]$Name) {
    $shot = New-Object System.Drawing.Bitmap $area.Width, $area.Height
    [System.Drawing.Graphics]::FromImage($shot).CopyFromScreen(0, 0, 0, 0, $shot.Size)
    $shot.Save((Join-Path $Out "$Name.png"))
}
$env:TFT_LIVE_LOGS = $logs; $env:TFT_LIVE_TRACE = $trace; $env:TFT_LIVE_WINDOW = "TFT smoke"
$process = Start-Process $Exe -PassThru
try {
    Start-Sleep 2
    Measure-Cpu "waiting for the game" 8

    $form = New-Object System.Windows.Forms.Form
    $form.Text = "TFT smoke"; $form.FormBorderStyle = "None"; $form.WindowState = "Maximized"
    $form.BackColor = [System.Drawing.Color]::FromArgb(16, 20, 28)
    $form.Show(); Wait-Pumping 500
    $area = $form.ClientRectangle
    "Screen: $($area.Width) x $($area.Height)"
    function Add-Text([string]$Text, [double]$X, [double]$Y) {
        $label = New-Object System.Windows.Forms.Label
        $label.Text = $Text; $label.AutoSize = $true; $label.ForeColor = [System.Drawing.Color]::White
        # Grows with the screen, as it does in the game.
        $label.Font = New-Object System.Drawing.Font "Segoe UI", (10 * $area.Height / 768)
        $label.Location = New-Object System.Drawing.Point ([int]($X * $area.Width)), ([int]($Y * $area.Height))
        $label.Padding = 0; $label.Margin = 0
        $form.Controls.Add($label); $label
    }
    $round = Add-Text "1-2" 0.393 0.008
    $level = Add-Text "Lvl. 4" 0.146 0.818
    $xp = Add-Text "2/10" 0.205 0.818
    $gold = Add-Text "12" 0.490 0.818
    $shop = 0..4 | ForEach-Object { Add-Text @("Jax", "Ezreal", "Jhin", "Ashe", "Jhin")[$_] (0.255 + 0.105 * $_) 0.96 }

    $started = "RMS for resource 'lol-gsm-server/v1/gsm/game-update/IN_PROGRESS' payload '{`"id`":77,`"queueId`":1220,`"playerCredentials`":{`"gameId`":77,`"puuid`":`"$secretId`"}}'", "LogTFT: Entering LobbyState[ETFTLobbyState::InGame]"
    Write-Log $started
    Expect "the match started" { param($s) $s.playing -and $s.queue -eq 1220 }
    Expect "round 1-2" { param($s) $s.round -eq "1-2" }
    Expect "level 4" { param($s) $s.level -eq 4 }
    Expect "gold 12" { param($s) $s.gold -eq 12 }
    Expect "five cards in the shop" { param($s) ($s.shop -join ",") -eq "Jax,Ezreal,Jhin,Ashe,Jhin" }

    Write-Log "Scheduled phase garbage collection / Phase[ETFTPhaseType::PlanningDeparture]"
    Expect "combat" { param($s) $s.phase -eq "walka" }
    Write-Stats 3 "DA_19_Ahri", "DA_Ashe19"
    Expect "own HP and board from the file" { param($s) $s.hp -eq 3 -and $s.units -eq 2 }
    $gold.Text = "54"; Expect "gold 54" { param($s) $s.gold -eq 54 }
    $gold.Text = "7"; Expect "gold 7" { param($s) $s.gold -eq 7 }
    $gold.Text = "101"; Expect "gold 101" { param($s) $s.gold -eq 101 }
    $gold.Text = "11"; Expect "gold 11" { param($s) $s.gold -eq 11 }
    $gold.Text = "0"; Expect "gold 0" { param($s) $null -ne $s.gold -and $s.gold -eq 0 }
    $gold.Text = "69"; Expect "gold 69" { param($s) $s.gold -eq 69 }
    # An old number must not stay when the new one cannot be read.
    $gold.Text = "##"; Expect "unreadable gold" { param($s) $null -eq $s.gold }
    $gold.Text = "25"; Expect "gold 25" { param($s) $s.gold -eq 25 }
    $round.Text = "1-3"; Expect "round 1-3" { param($s) $s.round -eq "1-3" }
    $level.Text = "Lvl. 5"; $xp.Text = "6/20"; Expect "level 5" { param($s) $s.level -eq 5 }
    $shop[0].Text = "Ahri"; Expect "a new card" { param($s) $s.shop[0] -eq "Ahri" }
    $shop[1].Text = "Vi"; Expect "a very short name" { param($s) ($s.shop -join ",") -eq "Ahri,Vi,Jhin,Ashe,Jhin" }
    $shop[3].Text = ""; Expect "a bought card" { param($s) ($s.shop -join ",") -eq "Ahri,Vi,Jhin,-,Jhin" }
    $shop[3].Text = "Qqxzw"; Expect "an unreadable card" { param($s) ($s.shop -join ",") -eq "Ahri,Vi,Jhin,?,Jhin" }
    $shop[3].Text = "Ashe"
    $round.Text = "2-10"; Expect "round 2-10" { param($s) $s.round -eq "2-10" }

    Expect "a chance against seven rivals" { param($s) $s.rivals.Count -eq 7 -and $s.chance -and $s.chance[0] -gt 0 -and $s.chance[0] -lt 100 }
    Expect "how to unlock" { param($s) ($s.unlock -join "|") -match "Vayne: " -and ($s.unlock -join "|") -match "Tibbers: kup np. Annie" }
    Expect "no plan on the board in combat" { -not (Test-Drawing "TFT Live board") }
    Write-Log "Scheduled phase garbage collection / Phase[ETFTPhaseType::CombatDeparture]"
    Expect "the plan on the board" { param($s) $s.phase -eq "planowanie" -and (Test-Drawing "TFT Live board") }
    $shop[0].Text = "Braum"; $shop[2].Text = "Draven"
    Expect "what to buy" { param($s) $s.buy -eq "Braum (do planu);Draven (do planu)" -and (Test-Drawing "TFT Live shop") }
    Wait-Pumping 3000 # for the icons
    Save-Screen "plan"
    $shop[2].Text = ""; Expect "a champion was bought" { param($s) $s.held -eq 1 -and $s.buy -eq "Braum (do planu)" }
    $gold.Text = "0"; Expect "too little gold" { param($s) $s.gold -eq 0 -and $s.buy -eq "" }
    $gold.Text = "25"; Expect "gold again" { param($s) $s.buy -eq "Braum (do planu)" }
    $round.Text = "3-2"; Expect "a level of the plan" { param($s) $s.plan_level -and $s.plan_level[0] -eq 6 -and $s.plan_level[1] -eq 16 }

    $chatter = { 1..60 | ForEach-Object { "LogTFT: " + "x" * 190 } }
    Measure-Cpu "match, nothing changes" 10 { Write-Log (& $chatter) }
    Measure-Cpu "match, gold every second and shop every 3 s" 12 {
        param($second)
        Write-Log (& $chatter)
        $gold.Text = "$(20 + $second)"
        if ($second % 3 -eq 0) { $shop[1].Text = @("Vi", "Kai'Sa", "Annie")[($second / 3) % 3] }
    }
    # Worst case: everything that is read keeps moving and never gives any text.
    $random = New-Object Random 1
    $timer = New-Object System.Windows.Forms.Timer; $timer.Interval = 100
    $timer.Add_Tick({ foreach ($label in @($round, $level, $gold) + $shop) { $label.BackColor = [System.Drawing.Color]::FromArgb($random.Next(256), $random.Next(256), $random.Next(256)) } })
    $timer.Start()
    Measure-Cpu "match, everything flickers" 10 { Write-Log (& $chatter) }
    $timer.Stop()
    foreach ($label in @($round, $level, $gold) + $shop) { $label.BackColor = $form.BackColor }
    $gold.Text = "48"; Expect "gold 48 after the flicker" { param($s) $s.gold -eq 48 } 12
    Wait-Pumping 5000
    Save-Screen "match"

    # The menu: "Kompozycja", then "Bez kompozycji" or the first comp.
    $down = 0x28; $right = 0x27; $enter = 0x0D
    $button = 330 + 330 - 26 - 13 # as in src/window.rs
    [Native]::Click($button, 73); Wait-Pumping 700; Save-Screen "menu"
    foreach ($key in $down, $right, $enter) { [Native]::Press($key); Wait-Pumping 300 }
    Expect "no comp" { param($s) $null -eq $s.comp }
    Expect "no plan without a comp" { -not (Test-Drawing "TFT Live board") }
    [Native]::Click($button, 73); Wait-Pumping 700
    foreach ($key in $down, $right, $down, $down, $enter) { [Native]::Press($key); Wait-Pumping 300 }
    Expect "a comp from the menu" { param($s) $s.comp -eq "Qiyana Evelynn Reroll" -and (Test-Drawing "TFT Live board") }

    [Native]::Drag(400, 110, 450, 150)
    Expect "the window remembers its place" { (Get-Content (Join-Path $beside "tft-live-ustawienia.json") -Raw | ConvertFrom-Json).place -join "," -eq "380,100" }

    Write-Log "LogTFT: Exiting LobbyState[ETFTLobbyState::InGame]"
    Expect "the match ended" { param($s) -not $s.playing }
    $process.Refresh()
    "Memory: {0:N0} MB private, {1:N0} MB working set" -f ($process.PrivateMemorySize64 / 1MB), ($process.WorkingSet64 / 1MB)
    if ($process.HasExited) { $failed += "the program closed by itself" }
    Close-Program "after the match"
    Copy-Item (Join-Path (Split-Path $Exe) "tft-live-raport.txt") $Out
    # In the middle of a match, right after reading the screen.
    Write-Log $started
    foreach ($time in 1..5) {
        $process = Start-Process $Exe -PassThru
        $gold.Text = "$(60 + $time)"
        Expect "started again, gold $(60 + $time)" { param($s) $s.gold -eq 60 + $time }
        Close-Program "during a match, $time"
    }
    # Once for real: the comps of TFTAcademy.
    Remove-Item $academy
    $process = Start-Process $Exe -PassThru
    Expect "comps from TFTAcademy" { param($s) $s.comps -gt 10 } 20
    "Comps: $((Get-State).comps)"
    Close-Program "after the download"
    foreach ($file in Get-ChildItem $Out -File | Where-Object Extension -in ".jsonl", ".txt") {
        if (Select-String -Path $file -Pattern $secretName, $secretId, "Other 1" -SimpleMatch -Quiet) { $failed += "$($file.Name) contains player data" }
    }
}
finally {
    if (-not $process.HasExited) { Stop-Process $process }
}
""; $costs
if ($failed) { throw "Failed: $($failed -join '; ')" }
