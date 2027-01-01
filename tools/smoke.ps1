# Plays a short fake match: writes the files that the TFT client would write,
# draws the parts of the screen that are read, and checks that the program
# notices everything by itself. Measures the processor time on the way. The
# places are those of Tocker's Trials, the digits those of data/digits.txt.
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
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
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
  // Over before the program hears of its first step.
  public static void Flick(int x, int y, int toY) {
    SetCursorPos(x, y); mouse_event(2, 0, 0, 0, IntPtr.Zero);
    for (int step = 1; step <= 4; step++) SetCursorPos(x, y + (toY - y) * step / 4);
    mouse_event(4, 0, 0, 0, IntPtr.Zero);
  }
  public static void Point(int x, int y) { SetCursorPos(x, y); mouse_event(1, 1, 0, 0, IntPtr.Zero); }
  public static void Wheel(int steps) { mouse_event(0x800, 0, 0, unchecked((uint)(steps * 120)), IntPtr.Zero); }
  [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
  [DllImport("kernel32.dll")] static extern bool QueryThreadCycleTime(IntPtr thread, out ulong cycles);
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentThread();
  // Cycles of a millisecond. The usual processor time misses work under 16 ms.
  static double rate = Rate();
  static double Rate() {
    double best = 1;
    for (int go = 0; go < 20; go++) {
      ulong before, after; var watch = System.Diagnostics.Stopwatch.StartNew();
      QueryThreadCycleTime(GetCurrentThread(), out before);
      while (watch.Elapsed.TotalMilliseconds < 5) {}
      QueryThreadCycleTime(GetCurrentThread(), out after);
      best = Math.Max(best, (after - before) / watch.Elapsed.TotalMilliseconds);
    }
    return best;
  }
  public static double Busy(IntPtr process) { ulong cycles; QueryProcessCycleTime(process, out cycles); return cycles / rate; }
  // The newest line that the program has written to its trace.
  static string Last(string path) {
    using (var file = new System.IO.FileStream(path, System.IO.FileMode.Open, System.IO.FileAccess.Read, System.IO.FileShare.ReadWrite)) {
      var bytes = new byte[Math.Min(file.Length, 1 << 18)];
      file.Seek(-bytes.Length, System.IO.SeekOrigin.End);
      int length = file.Read(bytes, 0, bytes.Length), end = Array.LastIndexOf(bytes, (byte)10, length - 1);
      int start = end > 0 ? Array.LastIndexOf(bytes, (byte)10, end - 1) + 1 : 0;
      return end > start ? System.Text.Encoding.UTF8.GetString(bytes, start, end - start) : "";
    }
  }
  // Milliseconds until the program knows it, or -1.
  public static double Until(string path, string pattern, int most) {
    var watch = System.Diagnostics.Stopwatch.StartNew();
    var wanted = new System.Text.RegularExpressions.Regex(pattern);
    while (watch.ElapsedMilliseconds < most) {
      if (wanted.IsMatch(Last(path))) return watch.Elapsed.TotalMilliseconds;
      System.Threading.Thread.Sleep(2);
    }
    return -1;
  }
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr w, IntPtr l, uint flags, uint most, out IntPtr result);
  static volatile bool asking;
  static System.Threading.Thread asker;
  static System.Collections.Generic.List<double> answers;
  // Asks the window again and again how long it takes to answer.
  public static void StartAsking(IntPtr window) {
    asking = true; answers = new System.Collections.Generic.List<double>();
    asker = new System.Threading.Thread(() => {
      while (asking) {
        IntPtr result; var watch = System.Diagnostics.Stopwatch.StartNew();
        SendMessageTimeoutW(window, 0, IntPtr.Zero, IntPtr.Zero, 0, 2000, out result);
        answers.Add(watch.Elapsed.TotalMilliseconds);
        System.Threading.Thread.Sleep(5);
      }
    });
    asker.Start();
  }
  public static double[] StopAsking() { asking = false; asker.Join(); return answers.ToArray(); }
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
# The others have a single champion each, unless their boards are given.
function Write-Stats([int]$Hp, [string[]]$Units, [string[][]]$Rivals = @()) {
    # An id, and after a colon the ids of the items.
    $piece = {
        param($text)
        $id, $items = $text -split ":"
        $items = if ($null -eq $items) { "DA_AdaptiveHelm" } else { $items -split "," -ne "" }
        @{ championName = $id; starLevel = 2; itemNames = @($items); price = 1 }
    }
    $me = @{ PUUID = $secretId; riotIdGameName = $secretName; riotIdTagLine = "TEST"; health = $Hp; ffaStanding = 1; boardPieces = @($Units | ForEach-Object { & $piece $_ }) }
    $others = 1..7 | ForEach-Object { @{ PUUID = "other-$_"; riotIdGameName = "Other $_"; riotIdTagLine = "TEST"; health = 11; ffaStanding = $_ + 1; boardPieces = @($(if ($Rivals) { $Rivals[$_ - 1] } else { "DA_Vi19" }) | ForEach-Object { & $piece $_ }) } }
    @{ gameId = 77; queueId = 1220; statsBlock = @{ players = @($others) + $me } } | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $logs "TFTEoGStats.json") -Encoding utf8
}
function Get-State {
    if (-not (Test-Path $trace)) { return }
    # The program may be in the middle of writing the last line.
    foreach ($try in 1..25) {
        try { return Get-Content $trace -Tail 1 | ConvertFrom-Json }
        catch { if ($try -eq 25) { throw }; Start-Sleep -Milliseconds 20 }
    }
}
$failed = @()
# The machines of GitHub sometimes complain about their paging file, in windows
# that cover the cards of the augments.
function Close-Complaint {
    if (-not $env:GITHUB_ACTIONS) { return }
    foreach ($title in "Virtual Memory", "Performance Options", "System Properties") {
        $window = [Native]::FindWindowW("#32770", $title)
        if ($window -ne [IntPtr]::Zero) { [void][Native]::PostMessageW($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }
    }
}
function Expect([string]$What, [scriptblock]$Check, [int]$Seconds = 8) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        Close-Complaint
        $state = Get-State
        if ($state -and (& $Check $state)) { "OK    {0}: after {1:N1} s" -f $What, $watch.Elapsed.TotalSeconds; return }
        Wait-Pumping 50
    }
    "FAIL  ${What}: $(Get-State | ConvertTo-Json -Compress)"
    if (-not $failed) { Write-Screen }
    $script:failed += $What
}
# Puts the screen into the log, in grey and half as wide, for those who cannot
# download the pictures: the base64 of a gzip file with one byte for each pixel.
function Write-Screen {
    $whole = New-Object System.Drawing.Bitmap $area.Width, $area.Height
    [System.Drawing.Graphics]::FromImage($whole).CopyFromScreen(0, 0, 0, 0, $whole.Size)
    $shot = New-Object System.Drawing.Bitmap $whole, ([int]($area.Width / 2)), ([int]($area.Height / 2))
    $box = New-Object System.Drawing.Rectangle 0, 0, $shot.Width, $shot.Height
    $data = $shot.LockBits($box, "ReadOnly", "Format32bppArgb")
    $pixels = New-Object byte[] ($data.Stride * $shot.Height)
    [Runtime.InteropServices.Marshal]::Copy($data.Scan0, $pixels, 0, $pixels.Length); $shot.UnlockBits($data)
    $grey = New-Object byte[] ($shot.Width * $shot.Height)
    for ($at = 0; $at -lt $grey.Length; $at++) { $grey[$at] = $pixels[4 * $at + 1] }
    $small = New-Object IO.MemoryStream
    $zip = New-Object IO.Compression.GZipStream $small, ([IO.Compression.CompressionLevel]::Optimal)
    $zip.Write($grey, 0, $grey.Length); $zip.Dispose()
    $text = [Convert]::ToBase64String($small.ToArray())
    for ($at = 0; $at -lt $text.Length; $at += 4000) { "SCREEN $($shot.Width)x$($shot.Height) $($text.Substring($at, [Math]::Min(4000, $text.Length - $at)))" }
}
# Every copy of the screen costs the graphics card, which no machine here has.
function Get-Grabs { $state = Get-State; if ($state.grabs) { $state.grabs } else { 0 } }
# Without a graphics card the window manager draws the screen with the
# processor, so its time tells what each copy of the screen costs Windows.
function Get-Drawing {
    try { (Get-Process dwm -ErrorAction Stop | ForEach-Object { $_.TotalProcessorTime.TotalMilliseconds } | Measure-Object -Sum).Sum }
    catch { 0 }
}
function Measure-Cpu([string]$What, [int]$Seconds, [scriptblock]$EverySecond = {}) {
    $before = [Native]::Busy($process.Handle); $grabbed = Get-Grabs; $drawn = Get-Drawing
    $watch = [Diagnostics.Stopwatch]::StartNew()
    for ($second = 0; $second -lt $Seconds; $second++) {
        & $EverySecond $second
        Wait-Pumping ([Math]::Max(0, ($second + 1) * 1000 - $watch.ElapsedMilliseconds))
    }
    $percent = ([Native]::Busy($process.Handle) - $before) / $watch.ElapsedMilliseconds * 100
    $grabs = ((Get-Grabs) - $grabbed) / $watch.Elapsed.TotalSeconds
    $drawn = ((Get-Drawing) - $drawn) / $watch.ElapsedMilliseconds * 100
    "CPU   {0}: {1:N2}% of one core, window manager {2:N1}%, {3:N1} copies of the screen a second{4}" -f $What, $percent, $drawn, $grabs, $(if ((Get-State).quick) { ", by duplication" }) | Tee-Object -Variable line | Out-Host
    $script:costs += $line
}
$costs = @()
# How long the program needs to know what has just changed on the screen. The
# change comes at a random moment between two looks.
function Measure-Reaction([string]$What, [int]$Times, [int]$Rest, [scriptblock]$Change) {
    $took = @(foreach ($time in 1..$Times) {
        Wait-Pumping ($Rest + $random.Next(400))
        $wanted = & $Change $time
        [System.Windows.Forms.Application]::DoEvents()
        [Native]::Until($trace, $wanted, 5000)
    })
    if ($took -contains -1) { $script:failed += "never noticed: $What"; "Last: $(Get-State | ConvertTo-Json -Compress -Depth 4)" | Out-Host }
    Write-Times $What ($took | Where-Object { $_ -ge 0 })
}
function Write-Times([string]$What, [double[]]$Took) {
    $sorted = @($Took | Sort-Object)
    if (-not $sorted) { return }
    $middle, $last = $sorted[[Math]::Floor($sorted.Count / 2)], $sorted[-1]
    "TIME  {0}: {1:N0} ms in the middle, {2:N0} ms at most, {3} times" -f $What, $middle, $last, $sorted.Count | Tee-Object -Variable line | Out-Host
    $script:costs += $line
}
# The way a player closes it.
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
$data = Join-Path $beside "tft-live-data"; New-Item -ItemType Directory -Force $data | Out-Null
$academy = Join-Path $data "comps.json"; $graded = Join-Path $data "augments.json"
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$game = Get-Content (Join-Path $PSScriptRoot "../data/game.json") -Raw | ConvertFrom-Json
# The chosen comp once more with another champion, as a variant of it.
$twin = $game.comps | Where-Object name -eq "Kai'Sa Draven Reroll" | ConvertTo-Json -Depth 9 | ConvertFrom-Json
$twin.name = "Kai'Sa Draven Flex"; $twin.tier = "B"; $twin.tips = @(); $twin.board[1].id = "DA_Zac19"
# Only its guide knows what to do late in the match, so the chosen comp borrows that.
$late = @(@{ id = "DA_Rell19"; level = 9; instead = @(); items = @() }, @{ id = "DA_Yorick19"; level = $null; instead = @("DA_Illaoi19"); items = @() })
$twin | Add-Member -NotePropertyName late -NotePropertyValue $late
$twin.early = @(@{ id = "DA_Olaf19"; items = @() }, @{ id = "DA_Sett19"; items = @() }, @{ id = "DA_Zoe19"; items = @() }, @{ id = "DA_Draven19"; items = @("DA_InfinityEdge", "DA_RedBuff") })
@{ shape = 7; set = 19; fetched = $now; list = @($twin) } | ConvertTo-Json -Depth 9 | Set-Content $academy
$grades = @{ DA_TradeSector = 5.0; DA_SoloPlate = 4.3; DA_CommerceCore = 2.0 }
@{ shape = 7; set = 19; fetched = $now; list = $grades } | ConvertTo-Json | Set-Content $graded
$kinds = Join-Path $data "items.json"
@{ shape = 7; set = 19; fetched = $now; list = @{ DA_IllBeats19_Emblem = "A"; DA_Artifact_TitanicHydra = "S"; DA_Artifact_Fishbones = "B"; DA_Artifact_Mittens = "A"; DA_Artifact_GoldCollector = "S" } } | ConvertTo-Json | Set-Content $kinds
# Nothing new from BunnyMuffins, so the comps of the program stay.
$bunny = Join-Path $data "bunny.json"
@{ shape = 7; set = 19; fetched = $now; list = @() } | ConvertTo-Json | Set-Content $bunny
# How the chosen comp does in Double Up, and an artifact that helps its second carry.
$plan = $game.comps | Where-Object name -eq "Kai'Sa Draven Reroll"
$duo = Join-Path $data "duo.json"; $worn = Join-Path $data "worn.json"
$team = @{ who = @($plan.board | ForEach-Object { , @($_.id) }); place = 2.2; wins = 31.5; picks = 3.4 }
@{ shape = 7; set = 19; fetched = $now; list = @($team) } | ConvertTo-Json -Depth 9 | Set-Content $duo
$known = @{}; foreach ($one in $game.champions) { $known[$one.id] = @{ fetched = $now; items = @{} } }
$known["DA_Draven19"].items = @{ DA_Artifact_Fishbones = @(9000, 0.1) }
@{ shape = 7; set = 19; champions = $known } | ConvertTo-Json -Depth 9 | Set-Content $worn
# Public profiles of three rivals. They never leave this machine.
$profiles = Join-Path $env:TEMP "tft-live-profiles"; New-Item -ItemType Directory -Force $profiles | Out-Null
function Write-Profile([string]$Name, [string]$Rank, [string]$Carry) {
    $board = @(@{ id = $Carry; items2 = @("DA_KrakensFury", "DA_InfinityEdge", "DA_Deathblade"); tier = 3 })
    $board += "DA_Braum19", "DA_Olaf19", "DA_Illaoi19", "DA_Swain19" | ForEach-Object { @{ id = $_; items2 = @(); tier = 2 } }
    $last = 1, 4, 7, 2, 3, 8, 1, 5
    $matches = $last | ForEach-Object { @{ queueId = 1100; info = @{ units = $board; placement = $_ } } }
    $answer = @{ matches = @($matches); playerInfo = @{ rankedLeague = @($Rank, 312) }; seasonStats = @{ games = 210; avgPlace = 3.9 } }
    $answer = @{ props = @{ pageProps = @{ initialData = $answer } } } | ConvertTo-Json -Depth 12 -Compress
    "<html><script id=`"__NEXT_DATA__`" type=`"application/json`">$answer</script></html>" | Set-Content (Join-Path $profiles "$Name.html")
}
Write-Profile "Other 2" "GRANDMASTER I" "DA_Kaisa19"; Write-Profile "Other 3" "DIAMOND II" "DA_19_Ahri"; Write-Profile "Other 5" "EMERALD IV" "DA_Draven19"
$env:TFT_LIVE_PROFILES = $profiles
# Tips, rivals and the lobby are off until somebody switches them on.
@{ comp = "BunnyMuffins/Kai'Sa Draven Reroll"; asked = @("DA_Tibbers19"); advice = $true; rivals = $true; lobby = $true; region = "eune" } | ConvertTo-Json | Set-Content (Join-Path $beside "tft-live-settings.json")
function Test-Drawing([string]$Title) {
    $window = [Native]::FindWindowW([NullString]::Value, $Title)
    $window -ne [IntPtr]::Zero -and [Native]::IsWindowVisible($window)
}
function Save-Screen([string]$Name) {
    $shot = New-Object System.Drawing.Bitmap $area.Width, $area.Height
    [System.Drawing.Graphics]::FromImage($shot).CopyFromScreen(0, 0, 0, 0, $shot.Size)
    $shot.Save((Join-Path $Out "$Name.png"))
}
# The panel tells in the trace where everything on it can be clicked.
# The hotkeys that the player has changed, in the file of the game.
function Set-Hotkeys([string]$Sell) {
    $bytes = New-Object System.Collections.Generic.List[byte]
    foreach ($hotkey in @("IA_Stop", "None"), @("IA_PurchaseExp", "E"), @("IA_SellActor", $Sell)) {
        foreach ($text in $hotkey[0], $hotkey[1], "None", "None") {
            $bytes.AddRange([BitConverter]::GetBytes([int]($text.Length + 1)))
            $bytes.AddRange([Text.Encoding]::ASCII.GetBytes($text)); $bytes.Add(0)
        }
        $bytes.AddRange([byte[]]::new(6))
    }
    $folder = New-Item -ItemType Directory -Force (Join-Path $Out "SaveGames")
    [IO.File]::WriteAllBytes((Join-Path $folder "EnhancedInputUserSettings.sav"), $bytes.ToArray())
}
function Push([string]$Action) {
    foreach ($try in 1..60) {
        $panel = (Get-State).panel
        $zone = $panel.zones | Where-Object { $_[0] -like $Action } | Select-Object -First 1
        if (-not $zone) { Wait-Pumping 100; continue }
        if ($zone[2] -lt $panel.place[1] + $panel.size[1] - 12) {
            [Native]::Click($zone[1], $zone[2]); Wait-Pumping 500; return
        }
        [Native]::Point($panel.place[0] + 150, $panel.place[1] + 200)
        [Native]::Wheel(-2); Wait-Pumping 250
    }
    "FAIL  nothing to click: $Action"; $script:failed += "no $Action"
}
function Move-Panel([int]$Right, [int]$Down) {
    $place = (Get-State).panel.place
    [Native]::Drag($place[0] + 60, $place[1] + 8, $place[0] + 60 + $Right, $place[1] + 8 + $Down); Wait-Pumping 600
}
function Go-Home {
    foreach ($try in 1..5) { if ((Get-State).panel.screen -eq "Main") { return }; Push "Back" }
}
# The list of comps opens from the guide, or at once without a comp.
function Open-Comps {
    Go-Home
    if (-not ((Get-State).panel.zones | Where-Object { $_[0] -eq "Open(Comps)" })) { Push "Open(Guide)" }
    Push "Open(Comps)"
}
function Show-InPictures([bool]$Show) {
    if ((Get-State).out -eq $Show) {
        Push "Open(Settings)"; Push "Toggle(Shots)"
        if ($Show) { Expect "the overlay is in pictures" { param($s) -not $s.out } }
        else { Expect "the overlay is out of pictures" { param($s) $s.out } }
        Push "Back"
    }
}
function Save-Panel([string]$Name, [string]$Under = "") {
    $panel = (Get-State).panel
    $zone = $panel.zones | Where-Object { $Under -and $_[0] -eq $Under } | Select-Object -First 1
    if ($zone) { [Native]::Point($zone[1], $zone[2]) } else { [Native]::Point(20, 1000) }
    Wait-Pumping 500
    $shot = New-Object System.Drawing.Bitmap ([int]$panel.size[0] + 40), ([int]$panel.size[1] + 40)
    [System.Drawing.Graphics]::FromImage($shot).CopyFromScreen($panel.place[0] - 20, $panel.place[1] - 20, 0, 0, $shot.Size)
    $shot.Save((Join-Path $Out "panel-$Name.png"))
}
function Save-Scrolled([string]$Name) {
    $panel = (Get-State).panel
    [Native]::Point($panel.place[0] + 150, $panel.place[1] + 200); [Native]::Wheel(-6); Wait-Pumping 600
    Save-Panel $Name
}
# A picture of the panel. The game behind it is empty there.
function Test-InPicture {
    $place = (Get-State).panel.place
    $spot = New-Object System.Drawing.Bitmap 1, 1
    [System.Drawing.Graphics]::FromImage($spot).CopyFromScreen($place[0] + 150, $place[1] + 5, 0, 0, $spot.Size)
    $spot.GetPixel(0, 0).ToArgb() -ne $form.BackColor.ToArgb()
}
# The digits of the game, from the shapes that the program compares with.
$shapes = Get-Content (Join-Path $PSScriptRoot "../data/digits.txt")
$digits = 0..9 | ForEach-Object {
    $first = $_ * 15; $picture = New-Object System.Drawing.Bitmap 10, 14
    foreach ($row in 0..13) { foreach ($column in 0..9) {
        $shade = [Convert]::ToInt32([string]$shapes[$first + 1 + $row][$column], 16) * 17
        $picture.SetPixel($column, $row, [System.Drawing.Color]::FromArgb($shade, 240, 240, 240))
    } }
    @{ Picture = $picture; Ratio = [double]::Parse($shapes[$first].Split(" ")[1], [cultureinfo]::InvariantCulture) }
}
$bright = 1.0
function New-Number([string]$Text, [int]$Height, [bool]$Coin) {
    $start = if ($Coin) { 1.45 * $Height } else { 0 }
    $parts = foreach ($letter in $Text.ToCharArray()) {
        $dash = $letter -eq "-"
        $width = if ($dash) { 0.5 * $Height } else { $digits[[int][string]$letter].Ratio * $Height }
        @{ Letter = [string]$letter; Dash = $dash; Left = [int]$start; Width = [int]$width }
        $start += $width + 0.16 * $Height
    }
    $picture = New-Object System.Drawing.Bitmap ([int][Math]::Max($start, $Height)), $Height
    $to = [System.Drawing.Graphics]::FromImage($picture)
    $to.InterpolationMode = "HighQualityBilinear"; $to.PixelOffsetMode = "HighQuality"
    $matrix = New-Object System.Drawing.Imaging.ColorMatrix
    $matrix.Matrix00 = $matrix.Matrix11 = $matrix.Matrix22 = $script:bright
    $look = New-Object System.Drawing.Imaging.ImageAttributes; $look.SetColorMatrix($matrix)
    $paint = { param($r, $g, $b) New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb($r * $script:bright, $g * $script:bright, $b * $script:bright)) }
    if ($Coin) { $to.FillEllipse((& $paint 214 172 112), 0, 0, [int](1.1 * $Height), $Height) }
    foreach ($part in $parts) {
        if ($part.Dash) { $to.FillRectangle((& $paint 240 240 240), $part.Left, [int](0.52 * $Height), $part.Width, [int](0.2 * $Height)); continue }
        $place = New-Object System.Drawing.Rectangle $part.Left, 0, $part.Width, $Height
        $to.DrawImage($digits[[int]$part.Letter].Picture, $place, 0, 0, 10, 14, [System.Drawing.GraphicsUnit]::Pixel, $look)
    }
    $to.Dispose(); $picture
}
$env:TFT_LIVE_LOGS = $logs; $env:TFT_LIVE_TRACE = $trace; $env:TFT_LIVE_WINDOW = "TFT smoke"
$process = Start-Process $Exe -PassThru
try {
    Start-Sleep 2
    # The first start downloads the icons of the items.
    $icons = -1
    while ($icons -ne ($icons = @(Get-ChildItem $data -Recurse -Filter "*.rgba").Count) -or $icons -eq 0) { Start-Sleep 3 }
    $process.Refresh()
    "CPU   first start with $icons icons: $([int][Native]::Busy($process.Handle)) ms" | Tee-Object -Variable first | Out-Host
    Measure-Cpu "waiting for the game" 8

    # The console of the build machine and the taskbar may cover the shop.
    if ($env:CI) {
        (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 1
        $null = [Native]::ShowWindow([Native]::FindWindowW("Shell_TrayWnd", $null), 0)
    }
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
    $roundBox, $goldBox, $priceBox, $freeBox = 1..4 | ForEach-Object {
        $box = New-Object System.Windows.Forms.PictureBox; $box.SizeMode = "AutoSize"; $form.Controls.Add($box); $box
    }
    function Set-Round([string]$Text) {
        $script:roundText = $Text; $roundBox.Image = New-Number $Text 14 $false
        $roundBox.Location = New-Object System.Drawing.Point ([int](0.355 * $area.Width)), 13
    }
    # The coin and the number stand around their middle.
    function Set-Gold([string]$Text) {
        $script:goldText = $Text; $goldBox.Image = New-Number $Text 16 $true
        $goldBox.Location = New-Object System.Drawing.Point ([int](0.477 * $area.Width - $goldBox.Image.Width / 2)), 889
    }
    # The button for new cards: what it costs, and how many times it is free.
    function Set-Rerolls([string]$Price, [string]$Free) {
        $priceBox.Image = New-Number $Price 13 $true; $priceBox.Location = New-Object System.Drawing.Point 293, 1046
        $freeBox.Visible = $Free -ne ""
        if ($Free) { $freeBox.Image = New-Number $Free 12 $false; $freeBox.Location = New-Object System.Drawing.Point ([int](402 - $freeBox.Image.Width / 2)), 1018 }
    }
    # A menu over the game makes everything darker.
    function Set-Dark([bool]$Dark) { $script:bright = if ($Dark) { 0.4 } else { 1.0 }; Set-Round $roundText; Set-Gold $goldText }
    Set-Round "1-1"; Set-Gold "12"; Set-Rerolls "2"
    $box = @("Ahri changes the first augment to be gold this", "game.")
    $box = 0..1 | ForEach-Object { Add-Text $box[$_] 0.395 (0.083 + 0.024 * $_) }
    $level = Add-Text "Lvl. 4" 0.1272 0.818
    $xp = Add-Text "2/10" 0.1862 0.818
    $shop = 0..4 | ForEach-Object { Add-Text @("Jax", "Ezreal", "Jhin", "Ashe", "Jhin")[$_] (0.2362 + 0.1055 * $_) 0.963 }
    $sell = Add-Text "" 0.405 0.913

    $started = "RMS for resource 'lol-gsm-server/v1/gsm/game-update/IN_PROGRESS' payload '{`"id`":77,`"queueId`":1100,`"playerCredentials`":{`"gameId`":77,`"puuid`":`"$secretId`"}}'", "LogTFT: Entering LobbyState[ETFTLobbyState::InGame]"
    Write-Log $started
    Expect "the match started" { param($s) $s.playing -and $s.queue -eq 1100 }
    Expect "round 1-1" { param($s) $s.round -eq "1-1" }
    Expect "the encounter" { param($s) $s.encounter -eq "Golden Prelude" }
    foreach ($label in $box) { $label.Text = "" }
    Set-Round "1-2"; Expect "round 1-2" { param($s) $s.round -eq "1-2" }
    Expect "level 4" { param($s) $s.level -eq 4 }
    Expect "gold 12" { param($s) $s.gold -eq 12 }
    Expect "the interface of Tocker's Trials" { param($s) $s.clear -and [Math]::Abs($s.shift + 0.0188) -lt 0.002 }
    Expect "five cards in the shop" { param($s) ($s.shop -join ",") -eq "Jax,Ezreal,Jhin,Ashe,Jhin" }

    # The player knows better.
    function Set-Encounter([string]$Name) {
        $at = 0..($game.encounters.Count - 1) | Where-Object { $game.encounters[$_].name -eq $Name }
        Push "Open(Encounters)"; Push "Encounter(Some($at))"
        Expect "the encounter $Name" { param($s) $s.encounter -eq $Name -and $s.panel.screen -eq "Main" }
    }
    Show-InPictures $true; Save-Panel "encounter"
    Push "Open(Encounters)"; Save-Panel "encounters"; Push "Back"
    $xp4 = (Get-State).needed[3]; Set-Encounter "Cheaper Levels"
    Expect "cheaper levels" { param($s) $s.needed[3] -eq $xp4 - 2 }
    Set-Encounter "Reroll Subscription"
    # Nothing special ever happens there, so nobody is asked about it.
    Write-Log "LogTFT: SetActiveQueue=[1220] ActiveQueueId=[1220] GameId=[77]"
    Expect "no encounter in Tocker's Trials" { param($s) $s.queue -eq 1220 -and $null -eq $s.encounter }
    Open-Comps; Save-Panel "comps-new"
    Expect "no question about it" { param($s) -not ($s.panel.zones | Where-Object { $_[0] -eq "Open(Encounters)" }) }
    Go-Home
    Show-InPictures $false
    Expect "Windows hides the panel" { param($s) $s.out -and -not $s.panel.seen }
    Expect "a window that pictures do not show" { -not (Test-InPicture) }

    Write-Log "Scheduled phase garbage collection / Phase[ETFTPhaseType::PlanningDeparture]"
    Expect "combat" { param($s) $s.phase -eq "Combat" }
    Write-Stats 3 "DA_19_Ahri", "DA_Ashe19"
    Expect "own HP and board from the file" { param($s) $s.hp -eq 3 -and $s.units -eq 2 }
    Set-Gold "54"; Expect "gold 54" { param($s) $s.gold -eq 54 }
    Set-Gold "7"; Expect "gold 7" { param($s) $s.gold -eq 7 }
    Set-Gold "101"; Expect "gold 101" { param($s) $s.gold -eq 101 }
    Set-Gold "11"; Expect "gold 11" { param($s) $s.gold -eq 11 }
    Set-Gold "0"; Expect "gold 0" { param($s) $null -ne $s.gold -and $s.gold -eq 0 }
    Set-Gold "69"; Expect "gold 69" { param($s) $s.gold -eq 69 }
    # An old number must not stay when the new one cannot be read.
    Set-Gold ""; Expect "unreadable gold" { param($s) $null -eq $s.gold } 15
    Set-Gold "25"; Expect "gold 25" { param($s) $s.gold -eq 25 }
    Set-Round "1-3"; Expect "round 1-3" { param($s) $s.round -eq "1-3" }
    $level.Text = "Lvl. 5"; $xp.Text = "6/20"; Expect "level 5" { param($s) $s.level -eq 5 }
    $shop[0].Text = "Ahri"; Expect "a new card" { param($s) $s.shop[0] -eq "Ahri" }
    $shop[1].Text = "Vi"; Expect "a very short name" { param($s) ($s.shop -join ",") -eq "Ahri,Vi,Jhin,Ashe,Jhin" }
    $shop[3].Text = ""; Expect "a bought card" { param($s) ($s.shop -join ",") -eq "Ahri,Vi,Jhin,-,Jhin" }
    $shop[3].Text = "Qqxzw"; Expect "an unreadable card" { param($s) ($s.shop -join ",") -eq "Ahri,Vi,Jhin,?,Jhin" }
    $shop[3].Text = "Ashe"
    Set-Round "2-10"; Expect "round 2-10" { param($s) $s.round -eq "2-10" }

    Expect "a chance against seven rivals" { param($s) $s.rivals.Count -eq 7 -and $s.chance -and $s.chance[0] -gt 0 -and $s.chance[0] -lt 100 }
    Expect "how to unlock" { param($s) ($s.unlock -join "|") -match "Vayne: " -and ($s.unlock -join "|") -match "Tibbers: buy Annie" }
    Expect "no plan on the board in combat" { -not (Test-Drawing "TFT Live board") }
    Write-Log "Scheduled phase garbage collection / Phase[ETFTPhaseType::CombatDeparture]"
    Expect "the plan on the board" { param($s) $s.phase -eq "Planning" -and (Test-Drawing "TFT Live board") }
    $shop[0].Text = "Braum"; $shop[2].Text = "Draven"
    Expect "what to buy" { param($s) $s.buy -match '^Braum \(in plan\);Draven \(in plan\);Vi \((free place|\d .+)\)$' -and (Test-Drawing "TFT Live shop") }
    Wait-Pumping 3000 # for the icons
    Expect "a window that no picture shows" { param($s) $s.out -and -not (Test-InPicture) }
    # The program has to read what lies behind its own window.
    $before = (Get-State).panel.place
    Move-Panel (756 - $before[0]) 600
    Expect "the panel moved" { param($s) $s.panel.place[0] -eq 756 -and $s.panel.place[1] + $s.panel.size[1] -eq 1080 }
    Set-Gold "33"; Expect "gold behind the window" { param($s) $s.gold -eq 33 }
    Set-Gold "25"; Expect "gold behind the window again" { param($s) $s.gold -eq 25 }
    Move-Panel ($before[0] - 756) ($before[1] - (Get-State).panel.place[1])
    Show-InPictures $true
    Expect "a window that pictures show" { Test-InPicture }
    Save-Screen "plan"; Save-Panel "main"
    Show-InPictures $false
    $shop[2].Text = ""; Expect "a champion was bought" { param($s) $s.held -eq 1 -and $s.buy -like "Braum (in plan)*" }
    Set-Gold "0"; Expect "too little gold" { param($s) $s.gold -eq 0 -and $s.buy -eq "" }
    Set-Gold "25"; Expect "gold again" { param($s) $s.buy -like "Braum (in plan)*" }
    $shop[0].Text = ""; Expect "another one was bought" { param($s) $s.held -eq 2 }
    Show-InPictures $true; Save-Screen "bought"; Show-InPictures $false
    # One of them is dragged over the shop and sold.
    $cost = ($game.champions | Where-Object name -eq "Draven").cost
    $cards = $shop | ForEach-Object { $_.Text }
    foreach ($label in $shop) { $label.Text = "" }
    $sell.Text = "Sell for ${cost}g"; Wait-Pumping 2500
    $sell.Text = ""; foreach ($at in 0..4) { $shop[$at].Text = $cards[$at] }
    Set-Gold "$(25 + $cost)"; Expect "a sold champion" { param($s) $s.held -eq 0 } # both cost the same
    Set-Gold "25"; Expect "gold 25 again" { param($s) $s.gold -eq 25 }
    Set-Round "3-2"; Expect "a level of the plan" { param($s) $s.plan_level -and $s.plan_level[0] -eq 6 -and $s.plan_level[1] -eq 16 }

    # The game's Team Planner lies over the board and darkens the rest.
    Set-Dark $true
    Expect "no plan under the Team Planner" { param($s) $s.clear -eq $false -and -not (Test-Drawing "TFT Live board") -and -not (Test-Drawing "TFT Live shop") }
    Expect "gold and round stay known" { param($s) $s.gold -eq 25 -and $s.round -eq "3-2" }
    Set-Dark $false
    Expect "the plan after the Team Planner" { param($s) $s.clear -and (Test-Drawing "TFT Live board") }

    # Three augments to choose from.
    Set-Dark $true
    $names = "Trade Sector", "Commerce Core", "Solo Plate"
    $cards = 0..2 | ForEach-Object { Add-Text $names[$_] (0.24 + 0.22 * $_) 0.493 }
    $texts = 0..2 | ForEach-Object { Add-Text "Gain 3 gold now." (0.24 + 0.22 * $_) 0.6 }
    Expect "grades of the augments" { param($s) $s.offer -and ($s.offer | ForEach-Object { if ($_) { $_[1] } }) -join "," -eq "S,C,A+" -and $s.best -eq 0 }
    Expect "the grades are drawn, the plan is not" { (Test-Drawing "TFT Live augments") -and -not (Test-Drawing "TFT Live board") }
    Expect "the panel makes way for the cards" { param($s) $s.panel.size[1] -eq 40 }
    Push "Fold"; Expect "the panel stays open on demand" { param($s) $s.panel.size[1] -gt 200 }
    Show-InPictures $true
    Expect "the best augment is the first step" { param($s) $s.panel.steps[0] -eq "Take Trade Sector" }
    Push "Fold"; Save-Screen "augments"; Save-Panel "bar-augments"; Push "Fold"
    Show-InPictures $false
    $cards[0].Text = "Cooking Pot"; Expect "a new augment" { param($s) $s.offer -and $s.offer[0] -and $null -eq $s.offer[0][1] -and $s.best -eq 2 }
    # Whatever card the pointer was on has been taken.
    function Set-Pointer([double]$X, [double]$Y) { [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ([int]($X * $area.Width)), ([int]($Y * $area.Height)) }
    function Close-Cards { foreach ($label in $cards + $texts) { $label.Text = "" }; Set-Dark $false }
    Set-Pointer 0.5 0.6; Wait-Pumping 1200
    Close-Cards
    Expect "the choice is over" { param($s) $null -eq $s.offer -and -not (Test-Drawing "TFT Live augments") }
    Expect "the augment under the pointer was taken" { param($s) ($s.augments -join ",") -eq "Commerce Core" }
    Set-Pointer 0.05 0.1
    Expect "the plan is back" { Test-Drawing "TFT Live board" }
    # The panel lies on a card, on a computer where pictures always show it.
    Show-InPictures $true; Move-Panel -300 0
    Set-Dark $true
    foreach ($at in 0..2) { $cards[$at].Text = $names[$at]; $texts[$at].Text = "Gain 3 gold now." }
    Expect "grades next to the panel" { param($s) $s.offer -and ($s.offer | ForEach-Object { if ($_) { $_[1] } }) -join "," -eq "S,C,A+" }
    Expect "the same cards again: nothing was taken yet" { param($s) @($s.augments).Count -eq 0 }
    Close-Cards
    Expect "the second choice is over" { param($s) $null -eq $s.offer -and @($s.augments).Count -eq 0 }
    Move-Panel 300 0; Show-InPictures $false
    # Two augments that change the plan: two tanks in front, and a shuffled bench.
    # A round has one of them, so the second one comes later.
    $places = (Get-State).stands
    foreach ($offer in @("3-2", "Twin Guardians", "Cooking Pot", "Iron Assets"), @("3-3", "Pandora's Items", "Trade Sector", "Solo Plate")) {
        $now, $taken = $offer
        Set-Round $now; Expect "round $now of the offer" { param($s) $s.round -eq $now }
        Set-Dark $true
        foreach ($at in 0..2) { $cards[$at].Text = $taken[$at]; $texts[$at].Text = "Gain 3 gold now." }
        Expect "$($taken[0]) on offer" { param($s) $s.offer -and $s.offer[0] -and $s.offer[0][0] -eq $taken[0] }
        Set-Pointer 0.276 0.6; Wait-Pumping 1200
        Close-Cards
        Expect "$($taken[0]) was taken" { param($s) $null -eq $s.offer -and @($s.augments) -contains $taken[0] }
        Set-Pointer 0.05 0.1
    }
    Expect "two champions in the first row" { param($s) @($s.stands | Where-Object { $_[0] -eq 0 }).Count -eq 2 }
    "Places: $($places | ConvertTo-Json -Compress) > $((Get-State).stands | ConvertTo-Json -Compress)"
    Show-InPictures $true; Wait-Pumping 800; Save-Panel "augments-main"; Push "Open(Augments)"; Save-Panel "augments-taken"
    # A wrong guess is taken back with a click, and with another one it is there again.
    $guesses = @((Get-State).augments).Count
    Push "Augment(*"; Expect "a corrected augment" { param($s) @($s.augments).Count -eq $guesses - 1 }
    Push "Back"
    Show-InPictures $false

    # Icons that the program downloaded.
    function Get-Icon([string]$Id) {
        $icon = Get-ChildItem $data -Recurse -Filter "$Id.rgba" | Select-Object -First 1
        if (-not $icon) { throw "The icon of $Id was not downloaded" }
        $bytes = [IO.File]::ReadAllBytes($icon.FullName); $side = 40
        $picture = New-Object System.Drawing.Bitmap $side, $side
        for ($at = 0; $at -lt $side * $side; $at++) {
            $r, $g, $b = $bytes[($at * 4)..($at * 4 + 2)]
            $picture.SetPixel($at % $side, [Math]::Floor($at / $side), [System.Drawing.Color]::FromArgb($r, $g, $b))
        }
        $picture
    }
    # The pointer was on one card, but the icon of another one comes up on the game.
    Set-Round "3-4"; Expect "round 3-4 of the offer" { param($s) $s.round -eq "3-4" }
    Set-Dark $true
    foreach ($at in 0..2) { $cards[$at].Text = @("Magic Roll", "Hold the Line", "Radiant Relics")[$at]; $texts[$at].Text = "Gain 3 gold now." }
    Expect "Magic Roll on offer" { param($s) $s.offer -and $s.offer[0] -and $s.offer[0][0] -eq "Magic Roll" }
    Set-Pointer 0.5 0.6; Wait-Pumping 1200
    Close-Cards
    Expect "the pointer was on Hold the Line" { param($s) $null -eq $s.offer -and @($s.augments) -contains "Hold the Line" }
    Set-Pointer 0.05 0.1
    Expect "the icon of Magic Roll is loaded" { Get-ChildItem $data -Recurse -Filter "DA_MagicRoll.rgba" }
    # Versions before 1.0.0 do not load it, and can still be measured.
    if (Get-ChildItem $data -Recurse -Filter "DA_MagicRoll.rgba") {
        $row = New-Object System.Windows.Forms.PictureBox
        $row.Image = Get-Icon "DA_MagicRoll"; $row.SizeMode = "StretchImage"
        $row.Size = New-Object System.Drawing.Size ([int](0.0198 * $area.Width)), ([int](0.0352 * $area.Height))
        $row.Location = New-Object System.Drawing.Point ([int](0.256 * $area.Width)), ([int](0.21 * $area.Height))
        $form.Controls.Add($row); $row.BringToFront()
        Expect "the icon tells that it was Magic Roll" { param($s) @($s.augments) -contains "Magic Roll" -and @($s.augments) -notcontains "Hold the Line" }
        $row.Visible = $false
    }
    Set-Round "3-3"; Expect "back in round 3-3" { param($s) $s.round -eq "3-3" }

    # Items on the bench.
    $sword = "DA_Component_BFSword"; $picture = Get-Icon $sword
    # Two on the bench and one beside it, where the game shows traits.
    $boxes = foreach ($slot in 0..2) {
        $box = New-Object System.Windows.Forms.PictureBox
        $box.Image = $picture; $box.Size = $picture.Size
        $box.Location = New-Object System.Drawing.Point @(8, 8, 64)[$slot], (240 + 60 * $slot)
        $form.Controls.Add($box); $box
    }
    Expect "two components on the bench" { param($s) $s.items.$sword -eq 2 }
    Expect "what to build" { param($s) $s.build.Count -eq 1 -and $s.build[0] -match "Kai" -and $s.next.Count -gt 0 }
    # Built: the advice must not wait for the next fight.
    $covered = (Get-State).covered; $boxes[0].Visible = $boxes[1].Visible = $false
    Expect "a finished item counts at once" { param($s) @($s.items.PSObject.Properties).Count -eq 0 -and $s.covered -eq $covered -and $s.build.Count -eq 0 }
    # Things that nobody planned: an emblem, an artifact, and parts for a choice.
    $boxes[2].Visible = $false
    $extra = "DA_IllBeats19_Emblem", "DA_Artifact_TitanicHydra", "DA_Component_ChainVest", "DA_Component_GiantsBelt", "DA_Component_NegatronCloak"
    $boxes = foreach ($slot in 0..4) {
        $box = New-Object System.Windows.Forms.PictureBox
        $box.Image = Get-Icon $extra[$slot]; $box.Size = $box.Image.Size
        $box.Location = New-Object System.Drawing.Point 8, (240 + 60 * $slot)
        $form.Controls.Add($box); $box
    }
    Expect "five things on the bench" { param($s) @($s.items.PSObject.Properties).Count -eq 5 }
    Expect "who wears them" { param($s) $s.gives.Count -eq 2 -and $s.build.Count -gt 0 }
    "Items: $((Get-State).build -join ', ') | $((Get-State).choices | ConvertTo-Json -Compress -Depth 5) | $((Get-State).gives | ConvertTo-Json -Compress -Depth 5)"
    "Against: $((Get-State).against -join ', ')"
    Show-InPictures $true; Save-Panel "items"; Show-InPictures $false
    foreach ($box in $boxes) { $box.Visible = $false }
    Expect "an empty bench" { param($s) @($s.items.PSObject.Properties).Count -eq 0 }

    # An anvil opens in place of the shop, the level and the gold.
    $shut = Get-State; $cardTexts = $shop | ForEach-Object { $_.Text }; $xpTexts = $level.Text, $xp.Text
    function Set-Anvil([string[]]$Names) {
        $script:offers = foreach ($at in 0..3) {
            $label = Add-Text $Names[$at] 0.3 0.901
            $label.Left = [int](@(0.314, 0.4405, 0.567, 0.694)[$at] * $area.Width - $label.Width / 2); $label
        }
    }
    foreach ($label in @($level, $xp) + $shop) { $label.Text = "" }
    $goldBox.Visible = $priceBox.Visible = $freeBox.Visible = $false
    Set-Anvil @("Titanic Hydra", "Fishbones", "Mittens", "Gold Collector")
    Expect "grades of the artifacts" { param($s) ($s.anvil | ForEach-Object { $_[1] }) -join "," -eq "S,B,A,S" }
    Expect "an artifact goes to whom it helped" { param($s) $s.anvil[1][2][0] -eq "Draven" }
    Expect "the best artifact goes to the carry" { param($s) $s.best_item -eq 0 -and $s.anvil[0][2][0] -eq "Kai'Sa" }
    Expect "they are drawn, the shop is not" { (Test-Drawing "TFT Live items") -and -not (Test-Drawing "TFT Live shop") }
    Expect "gold and level stay known" { param($s) $s.gold -eq $shut.gold -and $s.level -eq $shut.level }
    Show-InPictures $true; Wait-Pumping 1200; Save-Screen "anvil"; Show-InPictures $false
    foreach ($label in $offers) { $form.Controls.Remove($label) }
    # With a sword on the bench, one component finishes an item at once.
    $box = New-Object System.Windows.Forms.PictureBox
    $box.Image = $picture; $box.Size = $picture.Size; $box.Location = New-Object System.Drawing.Point 8, 240
    $form.Controls.Add($box)
    Set-Anvil @("Sparring Gloves", "Negatron Cloak", "Tear Of The Goddess", "B.F. Sword")
    Expect "components to choose from" { param($s) $s.items.$sword -eq 1 -and @($s.anvil).Count -eq 4 -and $s.anvil[1][0] -eq "DA_Component_NegatronCloak" }
    Expect "a component to keep on a shuffled bench" { param($s) $s.keep -and $s.keep[0] -eq $sword }
    "Anvil: $((Get-State).anvil | ConvertTo-Json -Compress -Depth 5), best $((Get-State).best_item)"
    Expect "the one that finishes an item" { param($s) $null -ne $s.best_item -and $s.anvil[$s.best_item][3] }
    Show-InPictures $true; Wait-Pumping 1200; Save-Screen "anvil-parts"; Show-InPictures $false
    foreach ($label in $offers) { $form.Controls.Remove($label) }
    $box.Visible = $false
    foreach ($at in 0..4) { $shop[$at].Text = $cardTexts[$at] }
    $level.Text, $xp.Text = $xpTexts
    $goldBox.Visible = $priceBox.Visible = $freeBox.Visible = $true
    Expect "the shop is back" { param($s) @($s.anvil).Count -eq 0 -and -not (Test-Drawing "TFT Live items") -and ($s.shop -join ",") -eq ($shut.shop -join ",") -and @($s.items.PSObject.Properties).Count -eq 0 }
    Expect "nobody was bought or sold meanwhile" { param($s) ($s.copies | ConvertTo-Json -Compress) -eq ($shut.copies | ConvertTo-Json -Compress) }

    # Somebody else's board: their items stand at the left, the shop is gone.
    $mine = Get-State; $drawn = Test-Drawing "TFT Live board"
    $same = { param($s) foreach ($what in "items", "copies", "shop", "level", "buy") { if (($s.$what | ConvertTo-Json -Compress) -ne ($mine.$what | ConvertTo-Json -Compress)) { return $false } }; $true }
    foreach ($label in @($level, $xp) + $shop) { $label.Text = "" }
    $goldBox.Visible = $priceBox.Visible = $freeBox.Visible = $false
    $leads = New-Object System.Windows.Forms.Panel
    $leads.BackColor = [System.Drawing.Color]::FromArgb(36, 68, 95)
    $leads.Location = New-Object System.Drawing.Point ([int](0.437 * $area.Width)), ([int](0.877 * $area.Height))
    $leads.Size = New-Object System.Drawing.Size ([int](0.135 * $area.Width)), ([int](0.074 * $area.Height))
    $form.Controls.Add($leads); $leads.BringToFront(); $box.Visible = $true
    Expect "the board of somebody else" { param($s) $s.away }
    Expect "no plan on their board" { -not (Test-Drawing "TFT Live board") -and -not (Test-Drawing "TFT Live shop") }
    Wait-Pumping 5000
    Expect "their items are not mine" { param($s) $s.away -and $s.gold -eq $mine.gold -and (& $same $s) }
    $leads.Visible = $box.Visible = $false
    foreach ($at in 0..4) { $shop[$at].Text = $cardTexts[$at] }
    $level.Text, $xp.Text = $xpTexts
    Set-Gold "$($mine.gold + 4)"
    $goldBox.Visible = $priceBox.Visible = $freeBox.Visible = $true
    Expect "at the own board again" { param($s) -not $s.away -and $s.gold -eq $mine.gold + 4 }
    Wait-Pumping 4500
    Expect "nothing was sold on the way" { param($s) (& $same $s) -and $drawn -eq (Test-Drawing "TFT Live board") }

    $chatter = { 1..60 | ForEach-Object { "LogTFT: " + "x" * 190 } }
    Wait-Pumping 3000
    Measure-Cpu "match, nothing changes" 10 { Write-Log (& $chatter) }
    Measure-Cpu "match, gold every second and shop every 3 s" 12 {
        param($second)
        Write-Log (& $chatter)
        Set-Gold "$(20 + $second)"
        if ($second % 3 -eq 0) { $shop[1].Text = @("Vi", "Kai'Sa", "Annie")[($second / 3) % 3] }
    }
    # Worst case: everything that is read keeps moving and never gives any text.
    $random = New-Object Random 1
    $timer = New-Object System.Windows.Forms.Timer; $timer.Interval = 100
    $timer.Add_Tick({ foreach ($label in @($roundBox, $level, $goldBox) + $shop) { $label.BackColor = [System.Drawing.Color]::FromArgb($random.Next(256), $random.Next(256), $random.Next(256)) } })
    $timer.Start()
    Measure-Cpu "match, everything flickers" 10 { Write-Log (& $chatter) }
    $timer.Stop()
    foreach ($label in @($roundBox, $level, $goldBox) + $shop) { $label.BackColor = $form.BackColor }
    Set-Gold "48"; Expect "gold 48 after the flicker" { param($s) $s.gold -eq 48 } 12
    # A dark screen without augments, while the board keeps moving.
    $unit = Add-Text "Unit" 0.4 0.45
    $timer = New-Object System.Windows.Forms.Timer; $timer.Interval = 100
    $timer.Add_Tick({ $unit.Left = 500 + $random.Next(700); $unit.BackColor = [System.Drawing.Color]::FromArgb($random.Next(256), 90, 90) })
    Set-Round "4-2"; Expect "round 4-2" { param($s) $s.round -eq "4-2" }
    Set-Dark $true; $timer.Start()
    Measure-Cpu "match, looking for augments" 12 { Write-Log (& $chatter) }
    $timer.Stop(); $unit.Text = ""; $unit.BackColor = $form.BackColor
    Set-Dark $false
    Expect "the plan is back without augments" { Test-Drawing "TFT Live board" }

    # All screens of the panel.
    Show-InPictures $true
    Save-Screen "match"; Save-Panel "match"
    Push "Open(Settings)"; Push "Toggle(Animations)"; Push "Toggle(Transitions)"; Push "Back"
    Measure-Cpu "opening and closing screens" 8 { param($second) if ($second % 2) { Push "Back" } else { Push "Open(Settings)" } }
    $middle = (Get-State).panel.place
    Measure-Cpu "the mouse on the panel" 5 {
        foreach ($step in 0..9) { [Native]::Point($middle[0] + 100, $middle[1] + 150 + 40 * $step); Wait-Pumping 80 }
    }
    Push "Open(Settings)"; Save-Panel "settings"
    Expect "the settings" { param($s) $s.panel.screen -eq "Settings" }
    Save-Panel "tip-risk" "Explain(0)"; Save-Panel "tip-key" "Explain(1)"
    foreach ($at in 1..6) {
        $words = (Get-State).unlock -join "|"
        Push "Open(Languages)"; if ($at -eq 1) { Save-Panel "languages" }
        Push "Language($at)"; Expect "language $at" { param($s) $s.panel.screen -eq "Settings" -and $s.unlock -join "|" -ne $words }
        Save-Panel "settings-$at"; Push "Back"; Save-Panel "match-$at"; Push "Open(Settings)"
    }
    Push "Open(Languages)"; Push "Language(0)"; Go-Home
    Push "Open(Sheets)"; Save-Panel "sheet-odds"
    foreach ($sheet in @(1, "fate"), @(2, "orbs"), @(7, "egg"), @(9, "secrets"), @(10, "history")) {
        Push "Sheet($($sheet[0]))"; Save-Panel "sheet-$($sheet[1])"
    }
    Expect "rounds of the match" { param($s) $s.past -ge 3 }
    Push "Sheet(11)"; Save-Panel "unlocks"; Push "Back"
    Expect "back at the start" { param($s) $s.panel.screen -eq "Main" }
    Push "Open(Guide)"; Save-Panel "guide"
    Expect "two variants in the guide" { param($s) @($s.panel.zones | Where-Object { $_[0] -like "Comp(Some(*" }).Count -eq 2 }
    Save-Scrolled "guide-2"; Save-Scrolled "guide-3"; Push "Back"
    # Every pull counts, however quick it is. Only the upper part moves the window.
    Push "Open(Guide)"; $panel = (Get-State).panel
    foreach ($pull in 1..4) {
        [Native]::Flick($panel.place[0] + 150, $panel.place[1] + 400, $panel.place[1] + 320)
        Expect "pull $pull" { param($s) [Math]::Abs($s.panel.scroll - 80 * $pull) -lt 1 } 3
    }
    Expect "the same screen in the same place" { param($s) $s.panel.screen -eq "Guide" -and $s.panel.place -join "," -eq ($panel.place -join ",") }
    Push "Back"; Push "Open(Settings)"; Push "Open(Languages)"; $panel = (Get-State).panel
    [Native]::Drag($panel.place[0] + 150, $panel.place[1] + 100, $panel.place[0] + 90, $panel.place[1] + 180); Wait-Pumping 500
    Expect "a short list does not move the window" { param($s) -not $s.panel.scrolls -and $s.panel.screen -eq "Languages" -and $s.panel.place -join "," -eq ($panel.place -join ",") }
    Push "Back"; Push "Back"
    Push "Fold"; Expect "a narrow bar" { param($s) $s.panel.size[1] -eq 40 }
    Save-Panel "bar"; Push "Fold"; Expect "the whole panel" { param($s) $s.panel.size[1] -gt 200 }
    # The same match in the other views. Each keeps its edge of the screen.
    Expect "steps to take" { param($s) @($s.panel.steps).Count -gt 0 }
    $whole = (Get-State).panel
    Push "Open(Settings)"; Push "View(1)"; Push "Back"
    Expect "the compact view" { param($s) $s.panel.size[0] -lt $whole.size[0] -and $s.panel.size[1] -lt $whole.size[1] -and $s.panel.size[1] -gt 100 }
    Expect "it stays at the same edge" { param($s) [Math]::Abs($s.panel.place[0] + $s.panel.size[0] - $whole.place[0] - $whole.size[0]) -le 2 -or $s.panel.place[0] -eq $whole.place[0] }
    Save-Panel "compact"
    Push "Fold"; Expect "a bar instead of the compact view" { param($s) $s.panel.size[1] -eq 40 }
    Push "Fold"; Expect "the compact view again" { param($s) $s.panel.size[1] -gt 100 -and $s.panel.size[0] -lt $whole.size[0] }
    Push "Open(Settings)"; Save-Panel "settings-view"; Push "View(0)"; Push "Back"
    Expect "everything again" { param($s) $s.panel.size[0] -eq $whole.size[0] }
    # The window for a second monitor. Without one it starts in the middle.
    Push "Open(Settings)"; Push "View(3)"
    Expect "the wide window" { param($s) $s.panel.size[0] -eq 932 -and $s.panel.place -join "," -eq "494,54" }
    Save-Panel "wide-settings"; Push "Back"; Save-Panel "wide"; Save-Panel "wide-tip" "Explain(0)"
    Push "Open(Guide)"; Save-Panel "wide-guide"; Push "Open(Comps)"; Save-Panel "wide-comps"; Go-Home
    Push "Open(Sheets)"; Save-Panel "wide-sheets"; Push "Back"
    Move-Panel 40 10
    Expect "a place of its own" { param($s) $s.panel.place -join "," -eq "534,64" -and (Get-Content (Join-Path $beside "tft-live-settings.json") -Raw | ConvertFrom-Json).wide_place -join "," -eq "534,64" }
    Push "Fold"; Expect "a bar in the place of the wide window" { param($s) $s.panel.size[1] -eq 40 -and $s.panel.place -join "," -eq "534,64" }
    Push "Fold"; Expect "the wide window again" { param($s) $s.panel.size[0] -eq 932 }
    Push "Open(Settings)"; Push "View(0)"; Push "Back"
    Expect "the panel in its own place" { param($s) $s.panel.size[0] -eq $whole.size[0] -and $s.panel.place[0] -eq $whole.place[0] }
    [Native]::Point(20, 1000)

    # A player who rolls does not wait until the shop was read.
    function Set-Shop([string[]]$Names) { foreach ($at in 0..4) { $shop[$at].Text = $Names[$at] } }
    function Get-Copies([string]$Name) { $all = (Get-State).copies; if ($all.$Name) { $all.$Name } else { 0 } }
    Set-Shop "Zoe", "Swain", "Lux", "Olaf", "Sett"; Set-Gold "40"
    Expect "a shop to roll in" { param($s) $s.shop[1] -eq "Swain" -and $s.gold -eq 40 }
    $swain = Get-Copies "Swain"; Wait-Pumping 600
    $shop[1].Text = ""; Set-Gold "37"; Wait-Pumping 250
    Set-Shop "Olaf", "Sett", "Swain", "Zoe", "Lux"; Set-Gold "35"
    Expect "bought and rolled at once" { param($s) $s.copies.Swain -eq $swain + 1 }
    Wait-Pumping 600
    Set-Shop "Lux", "Lux", "Zoe", "Swain", "Olaf"; Set-Gold "33"; Wait-Pumping 300
    $shop[3].Text = ""; Set-Gold "30"
    Expect "bought before the shop was read" { param($s) $s.copies.Swain -eq $swain + 2 }
    # The mouse lies on the card that was just clicked.
    Set-Shop "Sett", "Swain", "Olaf", "Lux", "Zoe"; Set-Gold "28"
    Expect "the next shop" { param($s) $s.shop[1] -eq "Swain" -and $s.gold -eq 28 }
    Wait-Pumping 600; $shop[1].Text = "Qqxzw"; Set-Gold "25"
    Expect "bought under the mouse" { param($s) $s.copies.Swain -eq $swain + 3 }
    # Rolling alone buys nothing.
    $all = (Get-State).copies | ConvertTo-Json -Compress
    foreach ($gold in "23", "21", "19") {
        Set-Shop @($shop[1..4] + $shop[0] | ForEach-Object { $_.Text -replace "Qqxzw", "Jax" }); Set-Gold $gold; Wait-Pumping 300
    }
    Expect "rolled three times" { param($s) $s.gold -eq 19 }
    Wait-Pumping 1200; Expect "nothing was bought" { param($s) ($s.copies | ConvertTo-Json -Compress) -eq $all }
    # Free cards cost nothing, so only the price of the champion is gone.
    Set-Rerolls "0" "8"; Expect "free rerolls" { param($s) $s.free -eq 8 }
    Set-Shop "Zoe", "Lux", "Swain", "Olaf", "Sett"; Expect "another shop to roll in" { param($s) $s.shop[2] -eq "Swain" }
    Wait-Pumping 600; $shop[2].Text = ""; Set-Gold "16"; Wait-Pumping 250
    Set-Shop "Olaf", "Sett", "Lux", "Zoe", "Jax"; Set-Rerolls "0" "7"
    Expect "bought and rolled for free" { param($s) $s.copies.Swain -eq $swain + 4 -and $s.free -eq 7 }
    Set-Rerolls "0" "12"; Expect "a dozen free rerolls" { param($s) $s.free -eq 12 }
    Set-Rerolls "2"; Expect "no free rerolls" { param($s) $s.free -eq 0 }
    Set-Gold "48"; Expect "gold 48 again" { param($s) $s.gold -eq 48 }

    # The key that sells, from the hotkeys of the game or chosen in the settings.
    Expect "the usual key that sells" { param($s) $s.sells -eq 0x45 }
    Set-Hotkeys "G"; Expect "the key that sells in the game" { param($s) $s.sells -eq 0x47 }
    Push "Open(Settings)"; Push "Open(Keys)"; Push "SellKey(Some(83))"
    Expect "a chosen key that sells" { param($s) $s.sells -eq 0x53 }
    Push "Open(Keys)"; Push "SellKey(None)"; Expect "the key of the game again" { param($s) $s.sells -eq 0x47 }
    Push "Open(Keys)"; Save-Panel "keys"; Push "Back"; Push "Back"
    $lux = Get-Copies "Lux"; $shop[2].Text = ""; Set-Gold "46"; Expect "somebody to sell" { param($s) $s.copies.Lux -eq $lux + 1 }
    Wait-Pumping 600
    [Native]::Press(0x47); Wait-Pumping 150; Set-Gold "48"
    Expect "sold with the key" { param($s) (Get-Copies "Lux") -eq $lux } 2

    # A finished comp gets better on a high level.
    $level.Text = "Lvl. 8"; $xp.Text = "10/68"; Expect "level 8" { param($s) $s.level -eq 8 }
    Expect "the late plan of a comp that is alike" { param($s) $s.late.Count -eq 2 -and $s.late[1][0] -eq "Yorick" }
    $shop[0].Text = "Yorick"; Expect "a late champion in the shop" { param($s) $s.buy -match "Yorick \(late game\)" }
    Show-InPictures $true; Save-Panel "late"; Save-Screen "late"

    # A full board on which the wrong champion wears the items of the carry.
    Write-Log "Scheduled phase garbage collection / Phase[ETFTPhaseType::PlanningDeparture]"
    Expect "another fight" { param($s) $s.phase -eq "Combat" }
    Write-Stats 60 "DA_Kaisa19:", "DA_Bard19:DA_KrakensFury", "DA_Draven19:", "DA_Zoe19:", "DA_Olaf19:", "DA_Sett19:", "DA_Lux19:", "DA_Jax19:"
    Expect "a full board" { param($s) $s.units -eq 8 }
    Write-Log "Scheduled phase garbage collection / Phase[ETFTPhaseType::CombatDeparture]"
    Expect "items on the wrong champion" { param($s) $s.misplaced -and $s.misplaced[0] -eq "Bard" -and $s.misplaced[1] -eq "Kai'Sa" }
    $box = New-Object System.Windows.Forms.PictureBox
    $box.Image = Get-Icon "DA_Consumable_ItemRemover"; $box.Size = $box.Image.Size
    $box.Location = New-Object System.Drawing.Point 8, 240; $form.Controls.Add($box)
    Expect "a remover comes before a sale" { param($s) $s.misplaced -and $s.misplaced[4] -eq "DA_Consumable_ItemRemover" }
    Save-Panel "remover"; $box.Visible = $false
    Expect "the remover is gone" { param($s) $s.misplaced -and -not $s.misplaced[4] }
    # What Thief's Gloves have rolled for one round is no item to move.
    Write-Stats 60 "DA_Kaisa19:", "DA_Bard19:DA_KrakensFury,DA_ThiefsGloves,DA_RedBuff", "DA_Draven19:", "DA_Zoe19:", "DA_Olaf19:", "DA_Sett19:", "DA_Lux19:", "DA_Jax19:"
    Expect "nothing to take from the gloves" { param($s) $null -eq $s.misplaced }
    Write-Stats 60 "DA_Kaisa19:", "DA_Bard19:DA_KrakensFury", "DA_Draven19:", "DA_Zoe19:", "DA_Olaf19:", "DA_Sett19:", "DA_Lux19:", "DA_Jax19:"
    Expect "items on the wrong champion again" { param($s) $s.misplaced }
    Expect "somebody better on the bench" { param($s) $s.swaps.Count -gt 0 }
    "Board: $((Get-State).swaps | ConvertTo-Json -Compress -Depth 5) | $((Get-State).misplaced | ConvertTo-Json -Compress -Depth 5)"
    "Money: $((Get-State).money | ConvertTo-Json -Compress -Depth 5)"
    Save-Panel "advice"
    Set-Gold "90"; Expect "gold 90" { param($s) $s.gold -eq 90 }
    "Money: $((Get-State).money | ConvertTo-Json -Compress -Depth 5)"; Save-Panel "advice-rich"
    Set-Gold "48"
    $level.Text = "Lvl. 5"; $xp.Text = "6/20"; Expect "level 5 again" { param($s) $s.level -eq 5 }

    # Without a comp, then the first one that fits what was bought.
    foreach ($name in "Braum", "Draven") {
        $shop[0].Text = $name; Expect "$name in the shop" { param($s) $s.shop[0] -eq $name }
        $shop[0].Text = ""; Expect "$name bought" { param($s) $s.shop[0] -eq "-" }
    }
    Open-Comps; Save-Panel "comps"
    Push "Pin(*"; Expect "a pinned comp" { param($s) $s.pinned -eq 1 }; Save-Panel "pinned"
    Push "Pin(*"; Expect "nothing is pinned" { param($s) $s.pinned -eq 0 }
    Push "Comp(None)"
    Expect "no comp" { param($s) $null -eq $s.comp -and $s.fits.Count -gt 0 -and $s.panel.screen -eq "Main" }
    Expect "no plan without a comp" { -not (Test-Drawing "TFT Live board") }
    $first = (Get-State).fits[0]
    "Fits: $((Get-State).fits -join ', ')"
    Push "Open(Comps)"; Save-Panel "fits"; Push "Comp(Some(*"
    Expect "a comp from the list" { param($s) $s.comp -eq $first -and (Test-Drawing "TFT Live board") }
    Expect "a code for the Team Planner" { param($s) $s.copied -and (Get-Clipboard) -match "^02[0-9a-f]{30}TFTSet19$" }
    Save-Panel "copied"

    # The first board of a guide, on the main screen while the match is young.
    Set-Round "2-3"; Expect "round 2-3" { param($s) $s.round -eq "2-3" }
    # It is a variant of another comp, so it is chosen on that one's page.
    if ((Get-State).comp -notlike "*Flex") {
        Open-Comps; Push "Tab(All)"; Push "Comp(Some(4))"
        Expect "one place for both variants" { param($s) $s.comp -like "Kai'Sa*" }
        Push "Open(Guide)"; Push "Comp(Some(5))"
    }
    Expect "a comp with an early board" { param($s) $s.comp -like "*Flex" -and $s.panel.screen -eq "Main" }
    Save-Panel "early"; Set-Round "4-2"; Expect "round 4-2 again" { param($s) $s.round -eq "4-2" }

    # A Rock emblem that nobody planned: Pyke is not needed for the trait any more.
    foreach ($at in 0..12) {
        if ((Get-State).comp -eq "Trickshot Vayne") { break }
        Open-Comps; Push "Tab(All)"
        if (@((Get-State).panel.zones | Where-Object { $_[0] -eq "Comp(Some($at))" }).Count) { Push "Comp(Some($at))" } else { Go-Home }
    }
    Expect "Trickshot Vayne" { param($s) $s.comp -eq "Trickshot Vayne" -and -not $s.spare }
    $boxes[0].Image = Get-Icon "DA_DemonVision19_Emblem"; $boxes[0].Visible = $true
    Expect "an emblem frees a place" { param($s) $s.spare -and $s.spare[1] -eq "Pyke" -and @($s.spare[2]) -contains "Rell" }
    Show-InPictures $true; Save-Panel "spare"; Show-InPictures $false
    $boxes[0].Visible = $false; Expect "the emblem is gone" { param($s) -not $s.spare }

    # Two teams of two. The others are known before the first fight.
    Expect "nobody was looked up in Tocker's Trials" { param($s) $s.lobby.Count -eq 0 }
    Write-Log "LogTFT: SetActiveQueue=[1160] ActiveQueueId=[1160] GameId=[77]"
    Expect "Double Up" { param($s) $s.queue -eq 1160 }
    Expect "everybody was looked up" { param($s) $s.lobby.Count -eq 7 -and @($s.lobby | Where-Object { -not $_[0] }).Count -eq 0 }
    Expect "three of them are known" { param($s) (@($s.lobby | Where-Object { $_[1] } | ForEach-Object { $_[1][1] }) | Sort-Object) -join "," -eq "Ahri,Draven,Kai'Sa" }
    Expect "a grade for Double Up" { param($s) $s.duo."BunnyMuffins/Kai'Sa Draven Reroll" -eq "S" }
    # Two copies of two stars each, for the player and for a rival.
    $small = "DA_Vi19", "DA_Braum19", "DA_Olaf19"; $big = $small + "DA_Swain19", "DA_Illaoi19", "DA_Lux19", "DA_Zoe19"
    $mine = "DA_Jhin19", "DA_Jhin19:", "DA_Olaf19:", "DA_Sett19:", "DA_Lux19:", "DA_Jax19:"
    $boards = 1..7 | ForEach-Object { , $small }; $boards[2] = $small + "DA_Xayah19", "DA_Xayah19"
    $level.Text = "Lvl. 8"; $xp.Text = "10/68"; Set-Gold "90"
    Expect "level 8 in Double Up" { param($s) $s.level -eq 8 -and $s.gold -eq 90 }
    Write-Stats 60 $mine $boards
    Expect "too early for three stars of expensive champions" { param($s) $s.units -eq 6 -and $s.copies.Jhin -ge 6 -and $null -eq $s.chase -and @($s.threats).Count -eq 0 }
    $boards = 1..7 | ForEach-Object { , $big }; $boards[2] = $big + "DA_Xayah19", "DA_Xayah19"
    Write-Stats 60 $mine $boards
    Expect "close to three stars" { param($s) $s.chase -and $s.chase[0] -eq "Jhin" -and $s.chase[2] -eq 0 -and $s.chase[3] -eq 10 -and $s.chase[5] -gt 0.01 }
    Expect "a rival who is close as well" { param($s) @($s.threats).Count -eq 1 -and $s.threats[0][0] -eq "Xayah" -and $s.threats[0][1] -eq 6 }
    # Two stars with items, and nobody else has a copy.
    $boards[4] = $big + "DA_Aurora19:DA_AdaptiveHelm,DA_AdaptiveHelm"
    Write-Stats 60 $mine $boards
    Expect "a rival who may get there" { param($s) @($s.threats).Count -eq 2 -and $s.threats[1][0] -eq "Aurora" -and $s.threats[1][1] -eq 3 } 4
    "Chase: $((Get-State).chase | ConvertTo-Json -Compress), threats: $((Get-State).threats | ConvertTo-Json -Compress -Depth 4), rivals: $((Get-State).rivals | ConvertTo-Json -Compress -Depth 4)"
    Show-InPictures $true; Save-Panel "duo"
    Expect "who carries the boards of the others" { param($s) @($s.rivals | Where-Object { $_[4] -eq "Aurora" -and $_[5] -eq 8 }).Count -eq 1 }
    Push "Open(Lobby)"; Save-Panel "lobby"; Save-Scrolled "lobby-2"; Push "Back"
    Push "EveryRival"; Save-Scrolled "duo-2"; Save-Scrolled "duo-3"
    # A fight, and the carousel after it. The compact view has the warning too.
    Push "Open(Settings)"; Push "View(1)"; Push "Back"; Save-Panel "duo-compact"
    Set-Round "4-3"; Write-Log "Scheduled phase garbage collection / Phase[ETFTPhaseType::PlanningDeparture]"
    Expect "components before the carousel" { param($s) $s.phase -eq "Combat" -and $s.round -eq "4-3" -and $s.panel.steps -contains "From the next carousel" }
    Push "Open(Settings)"; Push "View(0)"; Push "Back"; Save-Panel "fight"
    Write-Log "Scheduled phase garbage collection / Phase[ETFTPhaseType::CombatDeparture]"; Set-Round "4-4"
    Expect "components from the carousel first" { param($s) $s.phase -eq "Planning" -and $s.round -eq "4-4" -and $s.panel.steps[0] -eq "From the carousel" }
    Save-Panel "carousel"; Set-Round "4-5"
    Expect "no carousel any more" { param($s) $s.round -eq "4-5" -and $s.panel.steps -notcontains "From the carousel" }
    Push "Open(Settings)"; Push "Open(Regions)"; Save-Panel "regions"; Push "Region(None)"
    Expect "back in the settings" { param($s) $s.panel.screen -eq "Settings" }
    Push "Open(Regions)"; Push "Region(Some(1))"; Expect "EUNE again" { param($s) $s.home -eq "eune" }
    Open-Comps; Push "Tab(Duo)"; Save-Panel "duo-comps"; Push "Comp(Some(*"
    Expect "a comp for Double Up" { param($s) $s.comp -eq "Kai'Sa Draven Reroll" }
    Push "Open(Guide)"; Save-Panel "duo-guide"; Push "Back"
    Expect "everybody is still known" { param($s) @($s.lobby | Where-Object { $_[1] }).Count -eq 3 }
    # The file has the names, the switch decides.
    Push "Open(Settings)"; Push "Toggle(Lobby)"; Push "Back"
    Expect "nobody is looked up without the switch" { param($s) $s.lobby.Count -eq 0 }
    Show-InPictures $false

    # F8 hides everything and brings it back.
    $overlay = [Native]::FindWindowW("TftLiveOverlay", [NullString]::Value)
    [Native]::Press(0x77)
    Expect "everything is hidden" { param($s) $s.hidden -and -not (Test-Drawing "TFT Live board") -and -not [Native]::IsWindowVisible($overlay) }
    [Native]::Press(0x77)
    Expect "everything is back" { param($s) -not $s.hidden -and (Test-Drawing "TFT Live board") -and [Native]::IsWindowVisible($overlay) }

    Move-Panel -50 40
    Expect "the window remembers its place" { param($s) (Get-Content (Join-Path $beside "tft-live-settings.json") -Raw | ConvertFrom-Json).place -join "," -eq ($s.panel.place -join ",") -and $s.panel.place[0] -eq $before[0] - 50 }

    # How fast it is, from a change on the screen to a panel that shows it.
    $goldBox.Visible = $priceBox.Visible = $true
    $level.Text = "Lvl. 7"; $xp.Text = "6/60"; Set-Gold "50"; Set-Rerolls "2"
    $pool = @($game.champions | Where-Object { $_.cost -le 5 -and $_.name -cmatch '^[A-Z][a-z]{3,8}$' } | ForEach-Object name)
    function New-Shop { $names = @($pool | Get-Random -Count 5 -SetSeed ($script:seed++)); Set-Shop $names; '"shop":\["' + ($names -join '","') + '"\]' }
    $seed = 1; $purse = 99; $null = New-Shop
    $vest = "DA_Component_ChainVest"; $picture = Get-Icon $vest
    $vests = foreach ($slot in 0..1) {
        $box = New-Object System.Windows.Forms.PictureBox
        $box.Image = $picture; $box.Size = $picture.Size; $box.Location = New-Object System.Drawing.Point 8, (420 + 60 * $slot)
        $form.Controls.Add($box); $box
    }
    Expect "ready to be timed" { param($s) $s.phase -eq "Planning" -and $s.gold -eq 50 -and $s.level -eq 7 -and $s.items.$vest -eq 2 }
    Wait-Pumping 9000
    Measure-Reaction "gold while planning" 20 500 { param($time) $now = 20 + $time; Set-Gold "$now"; '"gold":' + $now + ',' }
    Measure-Reaction "XP while planning" 12 500 { param($time) $now = 2 * $time + 6; $xp.Text = "$now/60"; '"xp":' + $now + '[,}]' }
    Measure-Reaction "items while planning" 10 500 { param($time) $vests[1].Visible = $time % 2 -eq 0; '"items":\{[^}]*"' + $vest + '":' + (2 - $time % 2) + '[,}]' }
    Measure-Reaction "the first roll after a calm moment" 5 8600 { Set-Gold "$((--$script:purse))"; New-Shop }
    Measure-Reaction "a roll right after another one" 20 300 { Set-Gold "$((--$script:purse))"; New-Shop }
    # Somebody who knows what to look for rolls without waiting for the program.
    $overlay = [Native]::FindWindowW("TftLiveOverlay", [NullString]::Value)
    foreach ($pace in 1000, 600) {
        $skip = (Get-Item $trace).Length; $before = [Native]::Busy($process.Handle); $grabbed = Get-Grabs; $drawn = Get-Drawing; $watch = [Diagnostics.Stopwatch]::StartNew()
        [Native]::StartAsking($overlay)
        $shops = foreach ($roll in 1..20) {
            Set-Gold "$((--$script:purse))"; New-Shop
            Wait-Pumping ([Math]::Max(1, $roll * $pace - $watch.ElapsedMilliseconds))
        }
        $answers = [Native]::StopAsking()
        $percent = ([Native]::Busy($process.Handle) - $before) / $watch.ElapsedMilliseconds * 100
        $grabs = ((Get-Grabs) - $grabbed) / $watch.Elapsed.TotalSeconds
        $drawn = ((Get-Drawing) - $drawn) / $watch.ElapsedMilliseconds * 100
        $file = [IO.File]::Open($trace, "Open", "Read", "ReadWrite"); $null = $file.Seek($skip, "Begin")
        $reader = New-Object IO.StreamReader $file; $written = $reader.ReadToEnd(); $reader.Dispose()
        $read = @($shops | Where-Object { $written -cmatch $_ }).Count
        $slow = @($answers | Where-Object { $_ -gt 16 }).Count / $answers.Count * 100
        "TIME  a roll every $pace ms: $read of $($shops.Count) shops were read" | Tee-Object -Variable line | Out-Host; $costs += $line
        "CPU   a roll every {0} ms: {1:N2}% of one core, window manager {2:N1}%, {3:N1} copies of the screen a second" -f $pace, $percent, $drawn, $grabs | Tee-Object -Variable line | Out-Host; $costs += $line
        Write-Times "an answer of the window during that, $([int]$slow)% over 16 ms" $answers
    }
    foreach ($box in $vests) { $box.Visible = $false }

    Write-Log "LogTFT: Exiting LobbyState[ETFTLobbyState::InGame]"
    Expect "the match ended, and its comp is gone" { param($s) -not $s.playing -and -not $s.comp }
    $process.Refresh()
    "Memory: {0:N0} MB private, {1:N0} MB working set" -f ($process.PrivateMemorySize64 / 1MB), ($process.WorkingSet64 / 1MB)
    if ($process.HasExited) { $failed += "the program closed by itself" }
    Close-Program "after the match"
    $kept = Join-Path $beside "tft-live-settings.json"
    $chosen = Get-Content $kept -Raw | ConvertFrom-Json -AsHashtable
    if ($chosen.comp) { $failed += "the comp is still in the settings after the match" }
    $chosen.comp = "BunnyMuffins/Kai'Sa Draven Reroll"; $chosen.keep_comp = $true
    $chosen | ConvertTo-Json | Set-Content $kept
    # In the middle of a match, right after reading the screen.
    Write-Log $started
    foreach ($time in 1..5) {
        $process = Start-Process $Exe -PassThru
        Set-Gold "$(60 + $time)"
        Expect "started again, gold $(60 + $time)" { param($s) $s.gold -eq 60 + $time -and $s.comp }
        Close-Program "during a match, $time"
    }
    # Whoever wants to play the same comp again keeps it.
    $process = Start-Process $Exe -PassThru
    Expect "the match goes on" { param($s) $s.playing -and $s.comp }
    Write-Log "LogTFT: Exiting LobbyState[ETFTLobbyState::InGame]"
    Expect "the match ended, and the comp is kept" { param($s) -not $s.playing -and $s.comp }
    Close-Program "with the comp"
    Write-Log $started
    # Once for real, as on a new computer: comps and grades from the web.
    Remove-Item $academy, $graded, $kinds, $bunny, $duo, $worn, (Join-Path $beside "tft-live-settings.json")
    $process = Start-Process $Exe -PassThru
    Expect "comps from TFTAcademy" { param($s) $s.comps - $s.bunny -gt 10 } 20
    "Comps with things of traits: $((Get-State).things)"; Expect "idols and instruments" { param($s) $s.things -gt 0 }
    Expect "an answer about BunnyMuffins" { param($s) $s.bunny_look -match "Done|Failed" } 30
    # Some sites turn machines of data centers away.
    if ((Get-State).bunny_look -eq "Failed") { "SKIP  comps from BunnyMuffins: no answer to this machine" }
    else {
        Expect "comps from BunnyMuffins" { param($s) $s.bunny -gt 10 }
        foreach ($one in (Get-Content $bunny -Raw | ConvertFrom-Json).list) {
            "Bunny: $($one.tier) $($one.name) | $($one.tempo) | $($one.carry) | $($one.board.Count) champions, $(@($one.things).Count) things, $(@($one.augments).Count) augments, core $($one.core), needs $($one.needs)"
        }
    }
    "Comps: $((Get-State).comps), ideas: $((Get-State).groups)"
    Expect "an answer about Double Up" { param($s) $s.duo_look -match "Done|Failed" } 30
    if ((Get-State).duo_look -eq "Failed") { "SKIP  numbers from SeeMeta: no answer to this machine" }
    else {
        Expect "comps in Double Up" { param($s) @($s.duo.PSObject.Properties).Count -gt 10 }
        "Double Up: $((Get-State).duo | ConvertTo-Json -Compress)"
    }
    Expect "grades from TFTAcademy" { (Test-Path $graded) -and ((Get-Content $graded -Raw | ConvertFrom-Json).list.PSObject.Properties | Measure-Object).Count -gt 200 } 20
    Expect "tiers of items" { (Test-Path $kinds) -and ((Get-Content $kinds -Raw | ConvertFrom-Json).list.PSObject.Properties | Measure-Object).Count -gt 10 } 20
    Expect "no tips and no rivals at first" { param($s) $s.playing -and $s.shop.Count -eq 5 -and $s.buy -eq "" -and $s.fits.Count -eq 0 -and $s.rivals.Count -eq 0 -and $null -eq $s.chance }
    Show-InPictures $true; Save-Panel "first-start"
    Push "Open(Settings)"; Save-Panel "first-settings"; Save-Scrolled "first-settings-2"; Push "Back"
    Open-Comps; Save-Panel "all"; Push "Tab(Fits)"; Save-Panel "fits-off"; Go-Home
    # The buttons ask again, without a restart.
    function Test-Since([string]$Look, [long]$Since) { $Look -match '^Done\((\d+)\)$' -and [long]$Matches[1] -ge $Since }
    Expect "the newest patch of TFT" { param($s) $s.patch -match '^19\.\d+[a-z]?$' } 20
    "Patch: $((Get-State).patch)"
    Push "Open(Settings)"; Wait-Pumping 6000
    $since = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    Push "CheckLists"; Expect "the lists again" { param($s) Test-Since $s.lists $since } 20
    Push "CheckVersion"; Expect "the version again" { param($s) (Test-Since $s.version $since) -or $s.version -eq "Failed" -or $s.update } 20
    "Version: $((Get-State).version)"
    Save-Scrolled "updates"; Save-Panel "tip-license" "Explain(4)"; Push "Back"
    Close-Program "after the download"
    if (Test-Path (Join-Path $beside "tft-live-report.txt")) { $failed += "a report was written" }

    # A comp that both have, with its variants.
    if (Test-Path $bunny) {
        @{ comp = "BunnyMuffins/Zeri Fast 9"; shots = $true; updates = $false } | ConvertTo-Json | Set-Content (Join-Path $beside "tft-live-settings.json")
        $process = Start-Process $Exe -PassThru
        Expect "a comp with variants" { param($s) $s.comp -eq "Zeri Fast 9" }
        # The numbers of its champions come one after the other.
        $watch = [Diagnostics.Stopwatch]::StartNew()
        while ($watch.Elapsed.TotalSeconds -lt 25 -and (Get-State).worn -lt 7) { Wait-Pumping 500 }
        if ((Get-State).worn -eq 0) { "SKIP  numbers from tactics.tools: no answer to this machine" }
        else { Expect "numbers of its champions" { param($s) $s.worn -ge 7 } }
        Push "Open(Guide)"; Save-Panel "variants"; Close-Program "after the variants"
    }

    # The comp that puts the most next to its champions, such as the idol of Rock.
    $rich = (Get-Content $academy -Raw | ConvertFrom-Json).list | Sort-Object { @($_.things).Count } -Descending | Select-Object -First 1
    @{ comp = "TFTAcademy/$($rich.name)"; shots = $true; updates = $false } | ConvertTo-Json | Set-Content (Join-Path $beside "tft-live-settings.json")
    $process = Start-Process $Exe -PassThru
    Expect "a comp with things" { param($s) $s.comp -eq $rich.name -and $s.drawn_things -gt 0 -and (Test-Drawing "TFT Live board") } 20
    "Things: $($rich.name) $($rich.things | ConvertTo-Json -Compress)"
    Wait-Pumping 2500; Save-Screen "things"; Close-Program "after the things"

    # An old version puts the newest release in its place and starts it.
    $limit = (Invoke-WebRequest "https://api.github.com/repos/enviGit/tft-live-overlay/releases/latest" -SkipHttpErrorCheck).StatusCode
    if ($limit -ne 200) { "SKIP  update: GitHub answers $limit" }
    else {
        Write-Log "LogTFT: Exiting LobbyState[ETFTLobbyState::InGame]"
        $old = Join-Path $env:TEMP "tft-live-old"; New-Item -ItemType Directory -Force $old | Out-Null
        $oldExe = Join-Path $old "my overlay.exe"; Copy-Item $Exe $oldExe
        Copy-Item (Join-Path $beside "tft-live-data") $old -Recurse -Force
        @{ shots = $true } | ConvertTo-Json | Set-Content (Join-Path $old "tft-live-settings.json")
        $hash = (Get-FileHash $oldExe).Hash; $env:TFT_LIVE_VERSION = "0.0.1"
        $process = Start-Process $oldExe -PassThru
        Expect "a new version in place" { param($s) $s.update -like "Ready*" -and (Get-FileHash $oldExe).Hash -ne $hash } 40
        Save-Panel "update"
        Push "Update"
        if (-not $process.WaitForExit(5000)) { $failed += "did not close for the update" }
        Start-Sleep 2
        $new = Get-Process "my overlay" -ErrorAction SilentlyContinue
        if ($new) { "OK    the new version runs: $($new.Path)"; $new | Stop-Process } else { $failed += "the new version did not start" }
        Remove-Item Env:TFT_LIVE_VERSION
    }
    foreach ($file in Get-ChildItem $Out -File | Where-Object Extension -in ".jsonl", ".txt") {
        if (Select-String -Path $file -Pattern $secretName, $secretId, "Other 1" -SimpleMatch -Quiet) { $failed += "$($file.Name) contains player data" }
    }
}
finally {
    if (-not $process.HasExited) { Stop-Process $process }
}
""; $costs
if ($failed) { throw "Failed: $($failed -join '; ')" }
