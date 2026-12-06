param(
    [string]$ExePath = "$PSScriptRoot\dist\AntiAFK.exe"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class AntiAfkSmokeWin32 {
    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint flags);
    public struct RECT {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }
}
"@

$env:APPDATA = Join-Path $PSScriptRoot "target\smoke-appdata"
$process = $null
try {
    $process = Start-Process -FilePath $ExePath -PassThru
    Start-Sleep -Seconds 5
    $process.Refresh()

    if ($process.HasExited) {
        throw "AntiAFK exited with code $($process.ExitCode)"
    }
    if ($process.MainWindowHandle -eq 0) {
        throw "AntiAFK main window was not created"
    }

    $rect = New-Object AntiAfkSmokeWin32+RECT
    if (-not [AntiAfkSmokeWin32]::GetWindowRect($process.MainWindowHandle, [ref]$rect)) {
        throw "GetWindowRect failed"
    }

    $width = $rect.Right - $rect.Left
    $height = $rect.Bottom - $rect.Top
    if ($width -le 0 -or $height -le 0) {
        throw "Invalid window size: ${width}x${height}"
    }

    New-Item -ItemType Directory -Force -Path "$PSScriptRoot\artifacts" | Out-Null
    $screenshot = "$PSScriptRoot\artifacts\AntiAFK-smoke.png"
    $bitmap = New-Object System.Drawing.Bitmap -ArgumentList $width, $height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $hdc = $graphics.GetHdc()
    $printed = [AntiAfkSmokeWin32]::PrintWindow($process.MainWindowHandle, $hdc, 2)
    $graphics.ReleaseHdc($hdc)
    if (-not $printed) {
        throw "PrintWindow failed"
    }
    $bitmap.Save($screenshot, [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose()
    $bitmap.Dispose()

    Write-Output "Window: $($process.MainWindowTitle)"
    Write-Output "Size: ${width}x${height}"
    Write-Output "Screenshot: $screenshot"
    Write-Output "GUI smoke: PASS"
}
finally {
    if ($null -ne $process -and -not $process.HasExited) {
        Stop-Process -Id $process.Id -Force
        $process.WaitForExit()
    }
}
