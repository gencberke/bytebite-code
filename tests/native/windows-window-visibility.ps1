# Reports one acceptance host's windows by its exact PID; never by application name. Prints one JSON
# object with the state fields the macOS helper prints. Windows has no application-wide hide:
# minimizing the one acceptance window backgrounds the WebView2 controller.
param(
  [Parameter(Mandatory = $true)][int]$HostPid,
  [Parameter(Mandatory = $true)][ValidateSet('state', 'close', 'hide', 'restore', 'maximize')][string]$Mode
)
$ErrorActionPreference = 'Stop'

Add-Type -Namespace SphyrnaAcceptance -Name User32 -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr hwnd, uint message, System.IntPtr wParam, System.IntPtr lParam);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool ShowWindowAsync(System.IntPtr hwnd, int command);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr hwnd);
public delegate bool EnumWindowsProc(System.IntPtr hwnd, System.IntPtr lParam);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc callback, System.IntPtr lParam);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr hwnd, out uint pid);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern System.IntPtr GetWindow(System.IntPtr hwnd, uint command);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern int GetWindowLong(System.IntPtr hwnd, int index);
[System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)] public static extern int GetClassName(System.IntPtr hwnd, System.Text.StringBuilder name, int size);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr hwnd);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool IsIconic(System.IntPtr hwnd);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool IsZoomed(System.IntPtr hwnd);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern System.IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool CloseDesktop(System.IntPtr desktop);
[System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)] public static extern bool GetUserObjectInformation(System.IntPtr handle, int index, System.Text.StringBuilder info, int length, out int needed);
'@
$user32 = [SphyrnaAcceptance.User32]

# A locked session shows the secure desktop for input, which this process cannot open, or not by
# the name `Default`.
function Test-ScreenLocked {
  $desktop = $user32::OpenInputDesktop(0, $false, 0x0001)
  if ($desktop -eq [IntPtr]::Zero) { return $true }
  try {
    $name = New-Object System.Text.StringBuilder 256
    $needed = 0
    [void]$user32::GetUserObjectInformation($desktop, 2, $name, 512, [ref]$needed)
    return $name.ToString() -ne 'Default'
  } finally {
    [void]$user32::CloseDesktop($desktop)
  }
}

# The host's own top-level windows: not owned by another window, not tool windows, and not the
# input method windows every GUI thread gets.
$windows = New-Object System.Collections.Generic.List[IntPtr]
$callback = [SphyrnaAcceptance.User32+EnumWindowsProc]{
  param($hwnd, $unused)
  $owner = 0
  [void]$user32::GetWindowThreadProcessId($hwnd, [ref]$owner)
  if ($owner -ne $HostPid) { return $true }
  if ($user32::GetWindow($hwnd, 4) -ne [IntPtr]::Zero) { return $true }
  if (($user32::GetWindowLong($hwnd, -20) -band 0x80) -ne 0) { return $true }
  $class = New-Object System.Text.StringBuilder 256
  [void]$user32::GetClassName($hwnd, $class, 256)
  if (@('IME', 'MSCTFIME UI') -contains $class.ToString()) { return $true }
  $windows.Add($hwnd)
  return $true
}
[void]$user32::EnumWindows($callback, [IntPtr]::Zero)

$report = [ordered]@{ pid = $HostPid; mode = $Mode; screenLocked = (Test-ScreenLocked) }
if (-not (Get-Process -Id $HostPid -ErrorAction SilentlyContinue)) {
  $report.running = $false
  [Console]::Out.WriteLine((ConvertTo-Json -Compress -InputObject $report))
  exit 0
}
$shown = @($windows | Where-Object { $user32::IsWindowVisible($_) })
if ($Mode -ne 'state') {
  if ($shown.Count -ne 1) { throw "Expected one visible acceptance window" }
  $owner = 0
  [void]$user32::GetWindowThreadProcessId($shown[0], [ref]$owner)
  if ($owner -ne $HostPid) { throw "Acceptance window changed owner" }
  switch ($Mode) {
    'close' { $report.requested = @{ close = $user32::PostMessage($shown[0], 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) } }
    'maximize' { $report.requested = @{ maximize = $user32::ShowWindowAsync($shown[0], 3) } }
    'hide' { $report.requested = @{ minimize = $user32::ShowWindowAsync($shown[0], 6) } }
    'restore' {
      $report.requested = @{ restore = $user32::ShowWindowAsync($shown[0], 9) }
      [void]$user32::SetForegroundWindow($shown[0])
    }
  }
}
$foreground = $user32::GetForegroundWindow()
$report.running = $true
$report.hidden = $shown.Count -eq 0
$report.maximized = @($shown | Where-Object { $user32::IsZoomed($_) }).Count -gt 0
$report.minimized = @($shown | Where-Object { $user32::IsIconic($_) }).Count -gt 0
$report.active = $windows -contains $foreground
$report.windows = $shown.Count
[Console]::Out.WriteLine((ConvertTo-Json -Compress -InputObject $report))
