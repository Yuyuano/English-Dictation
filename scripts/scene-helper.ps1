# Scene helpers for real-window screenshots.
#   -Mode backdrop : fullscreen colourful gradient window that sits behind the app
#                    (lets the OS acrylic/translucency show through).
#   -Mode focus    : 4x4 invisible-ish window at the bottom-right corner, used to
#                    steal foreground focus so the app renders its unfocused state
#                    while staying fully visible.
# Prints "READY <hwnd>" once the window is up, then blocks.
param(
  [ValidateSet('backdrop', 'focus')]
  [string]$Mode = 'backdrop',
  [switch]$TopMost
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

if ($Mode -eq 'backdrop') {
  $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap($screen.Width, $screen.Height)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $rect = New-Object System.Drawing.Rectangle(0, 0, $screen.Width, $screen.Height)
  $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
    $rect,
    [System.Drawing.Color]::FromArgb(255, 24, 34, 74),
    [System.Drawing.Color]::FromArgb(255, 188, 216, 255),
    35.0
  )
  $g.FillRectangle($brush, $rect)
  # A few soft colour blobs so the blur is visible.
  $blobs = @(
    @{ X = 220; Y = 180; R = 360; Color = [System.Drawing.Color]::FromArgb(150, 255, 122, 60) },
    @{ X = 1580; Y = 300; R = 420; Color = [System.Drawing.Color]::FromArgb(140, 60, 190, 255) },
    @{ X = 900; Y = 880; R = 460; Color = [System.Drawing.Color]::FromArgb(120, 130, 255, 130) },
    @{ X = 1500; Y = 820; R = 300; Color = [System.Drawing.Color]::FromArgb(130, 255, 90, 170) }
  )
  foreach ($blob in $blobs) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddEllipse($blob.X - $blob.R / 2, $blob.Y - $blob.R / 2, $blob.R, $blob.R)
    $blobBrush = New-Object System.Drawing.SolidBrush($blob.Color)
    $g.FillPath($blobBrush, $path)
    $blobBrush.Dispose(); $path.Dispose()
  }
  $g.Dispose()

  $form = New-Object System.Windows.Forms.Form
  $form.FormBorderStyle = 'None'
  $form.StartPosition = 'Manual'
  $form.ShowInTaskbar = $false
  $form.Bounds = $screen
  $form.BackgroundImage = $bmp
  $form.BackgroundImageLayout = 'Stretch'
  if ($TopMost) { $form.TopMost = $true } else { $form.SendToBack() | Out-Null }
  $form.Show()
} else {
  $form = New-Object System.Windows.Forms.Form
  $form.FormBorderStyle = 'None'
  $form.StartPosition = 'Manual'
  $form.ShowInTaskbar = $false
  $form.TopMost = $true
  $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $form.Bounds = New-Object System.Drawing.Rectangle(($screen.Width - 6), ($screen.Height - 6), 6, 6)
  $form.BackColor = [System.Drawing.Color]::Black
  $form.Show()
  $form.Activate() | Out-Null
}

Write-Output "READY $($form.Handle.ToInt64())"
$form.Activate() | Out-Null
while ($true) {
  [System.Windows.Forms.Application]::DoEvents()
  Start-Sleep -Milliseconds 100
  if ($form.IsDisposed) { break }
}