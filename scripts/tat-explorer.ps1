# Tắt Explorer và giữ cho Windows không tự mở lại, để thử lúc không có Explorer. Chỉ chạy trên CI.
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Sh { [DllImport("user32.dll")] public static extern IntPtr GetShellWindow(); }
"@
$winlogon = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"
Set-ItemProperty $winlogon AutoRestartShell 0 -Type DWord
Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 3
if ([Sh]::GetShellWindow() -ne [IntPtr]::Zero -or (Get-Process explorer -ErrorAction SilentlyContinue)) { throw "Explorer vẫn còn" }
"Đã tắt Explorer, GetShellWindow() rỗng" | Out-Host
