<#
.SYNOPSIS
Capture one process window without moving focus, sending input, or reading the desktop.
.EXAMPLE
powershell -NoProfile -ExecutionPolicy Bypass -File tools/capture_ugn_window.ps1 -ProcessId 1234 -OutputPath .local/ugn-qa/launcher.png
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateRange(1, 2147483647)]
    [int]$ProcessId,

    [Parameter(Mandatory = $true)]
    [string]$OutputPath
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
if (-not ('UgnWindowCapture' -as [type])) {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;

public static class UgnWindowCapture {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    public struct Pixels { public int Sampled, NonBlack, Minimum, Maximum; }
    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool PrintWindow(IntPtr window, IntPtr deviceContext, uint flags);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);
    public static Pixels Inspect(Bitmap bitmap) {
        var result = new Pixels { Minimum = 255, Maximum = 0 };
        int step = Math.Max(1, Math.Min(bitmap.Width, bitmap.Height) / 200);
        // Inspect content away from the title bar and borders: a visible frame
        // around an otherwise black GPU surface is not a verified capture.
        for (int y = bitmap.Height / 10; y < bitmap.Height * 9 / 10; y += step)
            for (int x = bitmap.Width / 10; x < bitmap.Width * 9 / 10; x += step) {
                var color = bitmap.GetPixel(x, y);
                int maximum = Math.Max(color.R, Math.Max(color.G, color.B));
                int minimum = Math.Min(color.R, Math.Min(color.G, color.B));
                result.Sampled++;
                if (maximum > 8) result.NonBlack++;
                result.Minimum = Math.Min(result.Minimum, minimum);
                result.Maximum = Math.Max(result.Maximum, maximum);
            }
        return result;
    }
}
'@
}

$taskProcess = Get-Process -Id $ProcessId
$taskProcess.Refresh()
$taskHandle = $taskProcess.MainWindowHandle
if ($taskHandle -eq [IntPtr]::Zero) {
    throw "Process $ProcessId has no main window. Wait for its window to open, then retry."
}
[uint32]$taskWindowOwner = 0
[void][UgnWindowCapture]::GetWindowThreadProcessId($taskHandle, [ref]$taskWindowOwner)
if ($taskWindowOwner -ne $ProcessId) {
    throw 'The window does not belong to the requested process.'
}
$taskRect = New-Object UgnWindowCapture+Rect
if (-not [UgnWindowCapture]::GetWindowRect($taskHandle, [ref]$taskRect)) {
    throw 'Could not read the requested window bounds.'
}
$taskWidth = $taskRect.Right - $taskRect.Left
$taskHeight = $taskRect.Bottom - $taskRect.Top
if ($taskWidth -le 0 -or $taskHeight -le 0 -or $taskWidth -gt 16384 -or $taskHeight -gt 16384) {
    throw "Invalid window dimensions: $taskWidth x $taskHeight"
}
$taskDestination = [IO.Path]::GetFullPath($OutputPath)
if (Test-Path -LiteralPath $taskDestination) {
    throw "Capture destination already exists: $taskDestination"
}
[void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($taskDestination))
$taskBitmap = New-Object Drawing.Bitmap($taskWidth, $taskHeight)
$taskGraphics = [Drawing.Graphics]::FromImage($taskBitmap)
try {
    $taskDeviceContext = $taskGraphics.GetHdc()
    try {
        # PW_RENDERFULLCONTENT. This asks only this window to render itself.
        $taskCaptured = [UgnWindowCapture]::PrintWindow($taskHandle, $taskDeviceContext, 2)
    }
    finally {
        $taskGraphics.ReleaseHdc($taskDeviceContext)
    }
    $taskBitmap.Save($taskDestination, [Drawing.Imaging.ImageFormat]::Png)
    $taskPixels = [UgnWindowCapture]::Inspect($taskBitmap)
    $taskNonBlackFraction = $taskPixels.NonBlack / [double]$taskPixels.Sampled
    $taskResult = [pscustomobject]@{
        process_id = $ProcessId
        window_title = $taskProcess.MainWindowTitle
        path = $taskDestination
        width = $taskWidth
        height = $taskHeight
        print_window_succeeded = $taskCaptured
        nonblack_fraction = [Math]::Round($taskNonBlackFraction, 4)
        channel_range = $taskPixels.Maximum - $taskPixels.Minimum
        verified = ($taskCaptured -and $taskNonBlackFraction -gt 0.01 -and ($taskPixels.Maximum - $taskPixels.Minimum) -gt 8)
    }
    $taskResult | ConvertTo-Json
    if (-not $taskResult.verified) {
        throw "The saved window capture is blank or unavailable. Inspect $taskDestination; no desktop fallback was used."
    }
}
finally {
    $taskGraphics.Dispose()
    $taskBitmap.Dispose()
}
