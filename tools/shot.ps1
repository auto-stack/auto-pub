# 截取指定进程主窗口（PrintWindow，不抢前台）：powershell -File tools/shot.ps1 <pid> <out.png>
param([int]$ProcId, [string]$Out)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
}
"@
[void][W]::SetProcessDPIAware()
$p = Get-Process -Id $ProcId
$h = $p.MainWindowHandle
if ($h -eq 0) { Start-Sleep 2; $p.Refresh(); $h = $p.MainWindowHandle }
if ($h -eq 0) { Write-Output "nowindow"; exit 1 }
$r = New-Object W+R; [void][W]::GetWindowRect($h, [ref]$r)
$w = $r.Rt - $r.L; $hh = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $hh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$dc = $g.GetHdc()
$ok = [W]::PrintWindow($h, $dc, 2)
$g.ReleaseHdc($dc)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
Write-Output "rect=$($r.L),$($r.T),$w,$hh dpi=$([W]::GetDpiForWindow($h)) print=$ok visible=$([W]::IsWindowVisible($h)) iconic=$([W]::IsIconic($h))"
