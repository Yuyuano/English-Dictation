# Minimal Chrome DevTools Protocol client + window helpers for real-window UI
# automation and screenshots of the Tauri WebView2 app.
# Requires the app to be launched with:
#   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class WindowTools {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT point);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
'@

function Get-CdpTargets {
  param([int]$Port = 9222)
  Invoke-RestMethod "http://127.0.0.1:$Port/json/list" -TimeoutSec 5
}

function Connect-Cdp {
  param([int]$Port = 9222, [int]$TimeoutSec = 20)
  $target = Get-CdpTargets -Port $Port | Where-Object { $_.type -eq 'page' } | Select-Object -First 1
  if (-not $target) { throw 'no CDP page target' }
  $ws = [System.Net.WebSockets.ClientWebSocket]::new()
  $ct = [System.Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds($TimeoutSec))
  $null = $ws.ConnectAsync([Uri]$target.webSocketDebuggerUrl, $ct.Token).GetAwaiter().GetResult()
  return [pscustomobject]@{ Ws = $ws; NextId = 0; Buffer = [byte[]]::new(1048576); Ms = [System.IO.MemoryStream]::new() }
}

function Receive-CdpMessage {
  param($Session, [int]$TimeoutSec = 30)
  $buf = $Session.Buffer
  $deadline = (Get-Date).AddSeconds($TimeoutSec)
  while ((Get-Date) -lt $deadline) {
    $Session.Ms.SetLength(0)
    do {
      $seg = [ArraySegment[byte]]::new($buf)
      $cts = [System.Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(5))
      try {
        $res = $Session.Ws.ReceiveAsync($seg, $cts.Token).GetAwaiter().GetResult()
      } catch {
        throw "CDP receive failed: $($_.Exception.Message)"
      }
      if ($res.MessageType -eq [System.Net.WebSockets.WebSocketMessageType]::Close) { throw 'CDP socket closed' }
      $Session.Ms.Write($buf, 0, $res.Count)
    } until ($res.EndOfMessage)
    $text = [System.Text.Encoding]::UTF8.GetString($Session.Ms.ToArray())
    return ($text | ConvertFrom-Json)
  }
  throw 'CDP receive timeout'
}

function Invoke-Cdp {
  param($Session, [string]$Method, $Params = @{}, [int]$TimeoutSec = 30)
  $Session.NextId++
  $id = $Session.NextId
  $payload = @{ id = $id; method = $Method; params = $Params } | ConvertTo-Json -Depth 20 -Compress
  $bytes = [System.Text.Encoding]::UTF8.GetBytes($payload)
  $ct = [System.Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds($TimeoutSec))
  $null = $Session.Ws.SendAsync([ArraySegment[byte]]::new($bytes), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, $ct.Token).GetAwaiter().GetResult()
  $deadline = (Get-Date).AddSeconds($TimeoutSec)
  while ((Get-Date) -lt $deadline) {
    $msg = Receive-CdpMessage -Session $Session -TimeoutSec $TimeoutSec
    if ($null -ne $msg.id -and $msg.id -eq $id) {
      if ($msg.error) { throw "CDP error: $($msg.error.message)" }
      return $msg.result
    }
  }
  throw "CDP timeout waiting for $Method"
}

function Invoke-Js {
  param($Session, [string]$Expression, [int]$TimeoutSec = 30)
  $result = Invoke-Cdp -Session $Session -Method 'Runtime.evaluate' -Params @{
    expression            = $Expression
    returnByValue         = $true
    awaitPromise          = $true
    userGesture           = $true
  } -TimeoutSec $TimeoutSec
  if ($result.exceptionDetails) {
    throw "JS error: $($result.exceptionDetails.exception.description) :: $($result.exceptionDetails.text)"
  }
  return $result.result.value
}

function Close-Cdp {
  param($Session)
  try { $Session.Ws.Dispose() } catch {}
}

function Get-AppWindow {
  param([string]$ProcessName = 'english-dictation')
  $proc = Get-Process $ProcessName -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
  if (-not $proc) { throw 'app window not found' }
  return $proc
}

function Get-WindowRect {
  param([IntPtr]$Handle)
  $rect = New-Object WindowTools+RECT
  [WindowTools]::GetWindowRect($Handle, [ref]$rect) | Out-Null
  return $rect
}

function Save-WindowScreenshot {
  param([IntPtr]$Handle, [string]$Path, [int]$Pad = 0, [int]$Inset = 0)
  $rect = Get-WindowRect -Handle $Handle
  $width = $rect.Right - $rect.Left + 2 * $Pad - 2 * $Inset
  $height = $rect.Bottom - $rect.Top + 2 * $Pad - 2 * $Inset
  $bmp = New-Object System.Drawing.Bitmap($width, $height)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($rect.Left - $Pad + $Inset, $rect.Top - $Pad + $Inset, 0, 0, $bmp.Size)
  $dir = Split-Path -Parent $Path
  if ($dir) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
  $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  return $Path
}

function Set-AppFocused {
  param([IntPtr]$Handle)
  [WindowTools]::SetForegroundWindow($Handle) | Out-Null
  Start-Sleep -Milliseconds 350
}

# Toggle HWND_TOPMOST (-1) / HWND_NOTOPMOST (-2); used only when capturing
# screenshots over a full-screen backdrop helper.
function Set-WindowTopMost {
  param([IntPtr]$Handle, [bool]$On)
  $after = if ($On) { [IntPtr](-1) } else { [IntPtr](-2) }
  # SWP_NOMOVE(2) | SWP_NOSIZE(1) | SWP_NOACTIVATE(0x10)
  [WindowTools]::SetWindowPos($Handle, $after, 0, 0, 0, 0, 0x13) | Out-Null
  Start-Sleep -Milliseconds 200
}

# Creates a tiny helper window outside the app area and focuses it so the app
# receives a real "focus lost" event while remaining visible on screen.
function Set-AppUnfocused {
  param([IntPtr]$AppHandle)
  Add-Type -AssemblyName System.Windows.Forms
  $form = New-Object System.Windows.Forms.Form
  $form.Text = 'focus-helper'
  $form.FormBorderStyle = 'None'
  $form.StartPosition = 'Manual'
  $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $form.Location = New-Object System.Drawing.Point(($screen.Width - 120), 10)
  $form.Size = New-Object System.Drawing.Size(100, 60)
  $form.TopMost = $true
  $form.Show()
  $form.Activate() | Out-Null
  [WindowTools]::SetForegroundWindow($form.Handle) | Out-Null
  Start-Sleep -Milliseconds 400
  return $form
}

function Click-At {
  param([int]$X, [int]$Y)
  [WindowTools]::SetCursorPos($X, $Y) | Out-Null
  Start-Sleep -Milliseconds 80
  [WindowTools]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  [WindowTools]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 120
}