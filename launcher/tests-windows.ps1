# Opens the launcher as a player would, measures it, and takes a picture of each page.
param([string]$Exe, [string]$Pictures)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int a, int b, bool p);
  [DllImport("user32.dll")] public static extern void mouse_event(int f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int a, int b, uint f);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out int id);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr p);
  delegate bool Each(IntPtr w, IntPtr p);
  public struct Rect { public int L, T, R, B; }
  // The window a player sees. The program also has a tiny one, which Windows may take for the main one.
  public static IntPtr Of(int process) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((w, p) => {
      int id; Rect r; GetWindowThreadProcessId(w, out id);
      if (id == process && IsWindowVisible(w) && GetWindowRect(w, out r) && r.R - r.L > 300) found = w;
      return found == IntPtr.Zero;
    }, IntPtr.Zero);
    return found;
  }
}
'@
[void][Win]::SetProcessDPIAware()
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force | Out-Null } catch { Write-Host "The screen keeps its size: $_" }
New-Item -ItemType Directory -Force $Pictures | Out-Null

function Open($path) {
  $watch = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process $path -PassThru
  while ($true) {
    $p.Refresh()
    if ($p.HasExited) { throw "$path closed with code $($p.ExitCode)" }
    $window = [Win]::Of($p.Id)
    if ($window -ne 0) { break }
    if ($watch.Elapsed.TotalSeconds -gt 40) { throw "$path has no window" }
    Start-Sleep -Milliseconds 5
  }
  $p | Add-Member Opened $watch.ElapsedMilliseconds
  $p | Add-Member Window $window
  $p
}
function Click($p, $x, $y) {
  $r = New-Object Win+Rect; [void][Win]::GetWindowRect($p.Window, [ref]$r)
  [void][Win]::SetCursorPos($r.L + $x, $r.T + $y); Start-Sleep -Milliseconds 120
  [Win]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 60; [Win]::mouse_event(4, 0, 0, 0, 0)
}
function Shot($p, $name) {
  $r = New-Object Win+Rect; [void][Win]::GetWindowRect($p.Window, [ref]$r)
  $b = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($r.L, $r.T, 0, 0, $b.Size); $g.Dispose()
  $b.Save((Join-Path $Pictures "$name.png")); $b.Dispose()
}
function Measure-Launcher($path) {
  $times = @()
  # The first start reads the program from the disk; the others show what a player sees every day.
  foreach ($i in 1..4) {
    $p = Open $path; $times += $p.Opened
    if ($i -lt 4) { Start-Sleep 1; Stop-Process $p; $p.WaitForExit() }
  }
  Start-Sleep 9
  $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalSeconds
  Start-Sleep 5
  $p.Refresh()
  [pscustomobject]@{
    OpensMs = ($times -join ' '); MemoryMB = [int]($p.WorkingSet64 / 1MB); PrivateMB = [int]($p.PrivateMemorySize64 / 1MB)
    CpuPercent = [math]::Round(($p.TotalProcessorTime.TotalSeconds - $cpu) / 5 * 100, 1)
    SizeMB = [math]::Round((Get-ChildItem (Split-Path $path) -Recurse -File | Measure-Object Length -Sum).Sum / 1MB, 1)
  }
  Stop-Process $p; $p.WaitForExit()
}

$results = Measure-Launcher $Exe
$results | Format-List | Out-String | Write-Host
$results | ConvertTo-Json | Set-Content (Join-Path $Pictures 'measures.json')

$p = Open $Exe
# Above the runner's own console, which covers the screen.
[void][Win]::SetWindowPos($p.Window, [IntPtr]-1, 0, 0, 0, 0, 3)
foreach ($i in 1..7) { Shot $p "opening-$i"; Start-Sleep -Milliseconds 120 }
[void][Win]::SetForegroundWindow($p.Window)
Start-Sleep 5; Shot $p 'jogar'
Click $p 250 700; Start-Sleep 5; Shot $p 'notas'
Click $p 48 145; Start-Sleep 1; Shot $p 'instalacoes'
Click $p 1080 88; Start-Sleep 5; Shot $p 'nova-instalacao'
[Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1
Click $p 48 215; Start-Sleep 6; Shot $p 'explorar'
Click $p 48 285; Start-Sleep 1; Shot $p 'skin'
Click $p 48 735; Start-Sleep 1; Shot $p 'ajustes'
Click $p 48 65; Start-Sleep 1; Click $p 1110 80; Start-Sleep 1; Shot $p 'contas'
Click $p 600 330; Start-Sleep 8
$screen = [Windows.Forms.SystemInformation]::VirtualScreen
$b = New-Object Drawing.Bitmap $screen.Width, $screen.Height
$g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save((Join-Path $Pictures 'tela-entrar.png'))
$p.Refresh()
if ($p.HasExited) { throw 'the launcher closed by itself' }
$again = Start-Process $Exe -PassThru; [void]$again.WaitForExit(8000)
if (!$again.HasExited) { throw 'a second launcher opened' }
Get-Process LuxLauncher | Stop-Process
