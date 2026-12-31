# Đo tốc độ cuộn thư mục 20.000 file, so với bản đã phát hành. Tạo file nháp trong thư mục tạm: chỉ chạy trên máy ảo.
param([string]$New = "target\x86_64-pc-windows-msvc\release\qcfile.exe", [Parameter(Mandatory)][string]$Old, [int]$Rounds = 5)
$ErrorActionPreference = "Stop"
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Dc {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr Send(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int wide, int high, bool paint);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr w, IntPtr area, IntPtr region, uint flags);
    /// Mỗi lần cuộn 7 trang rồi vẽ lại cả danh sách ngay. Trả về số mili giây trung bình một lần.
    public static double Scroll(IntPtr list, int times) {
        Send(list, 0x115, (IntPtr)6, IntPtr.Zero);
        var clock = System.Diagnostics.Stopwatch.StartNew();
        for (int i = 0; i < times; i++) {
            for (int page = 0; page < 7; page++) Send(list, 0x115, (IntPtr)3, IntPtr.Zero);
            RedrawWindow(list, IntPtr.Zero, IntPtr.Zero, 0x101);
            Send(list, 0, IntPtr.Zero, IntPtr.Zero);
        }
        return clock.Elapsed.TotalMilliseconds / times;
    }
}
"@
$root = Join-Path $env:RUNNER_TEMP "do-cuon"
$many = Join-Path $root "nhieu"
$env:QCFILE_DU_LIEU = Join-Path $root "du-lieu"
New-Item $many, $env:QCFILE_DU_LIEU -ItemType Directory -Force | Out-Null
foreach ($i in 1..20000) { [IO.File]::WriteAllText("$many\Hóa đơn số $i.txt", "") }
$grown = @()
$found = @{ cu = @(); moi = @() }
foreach ($round in 1..$Rounds) {
    foreach ($name in "cu", "moi") {
        "che-do-thu=khong`r`ntab=$many`r`n" | Set-Content (Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt") -NoNewline -Encoding utf8
        $app = Start-Process (Resolve-Path $(if ($name -eq "cu") { $Old } else { $New })).Path -PassThru
        try {
            $clock = [Diagnostics.Stopwatch]::StartNew()
            while ($true) {
                $app.Refresh(); $main = $app.MainWindowHandle
                $list = if ($main -ne 0) { [Dc]::FindWindowEx($main, [IntPtr]::Zero, "SysListView32", [NullString]::Value) } else { [IntPtr]::Zero }
                if ($list -ne [IntPtr]::Zero -and [int][Dc]::Send($list, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero) -eq 20000) { break }
                if ($clock.Elapsed.TotalSeconds -gt 20) { throw "Bản $name không mở được 20.000 file" }
                Start-Sleep -Milliseconds 50
            }
            [Dc]::MoveWindow($main, 10, 10, 1000, 640, $true) | Out-Null
            [Dc]::SetForegroundWindow($main) | Out-Null
            Start-Sleep -Milliseconds 500
            [Dc]::Scroll($list, 20) | Out-Null
            $app.Refresh(); $before = $app.PrivateMemorySize64
            $found[$name] += [Dc]::Scroll($list, 120)
            $app.Refresh(); if ($name -eq "moi") { $grown += ($app.PrivateMemorySize64 - $before) / 1MB }
        } finally { if (-not $app.HasExited) { $app.Kill(); $app.WaitForExit() } }
    }
}
$middle = @{}
foreach ($name in $found.Keys) { $middle[$name] = ($found[$name] | Sort-Object)[[int][Math]::Floor($Rounds / 2)] }
"ĐO | cuộn 20.000 file, một lần vẽ cả danh sách: bản cũ {0:N2} ms, bản mới {1:N2} ms" -f $middle.cu, $middle.moi | Out-Host
"ĐO | từng lượt: cũ $(($found.cu | ForEach-Object { $_.ToString('N2') }) -join ' '), mới $(($found.moi | ForEach-Object { $_.ToString('N2') }) -join ' ')" | Out-Host
"ĐO | RAM riêng của bản mới tăng sau 120 lần cuộn: $(($grown | ForEach-Object { $_.ToString('N2') }) -join ' ') MB" | Out-Host
if (($grown | Measure-Object -Maximum).Maximum -gt 1) { throw "Cuộn làm app giữ thêm bộ nhớ" }
if ($middle.moi -gt $middle.cu * 1.1) { throw "Cuộn chậm hơn bản cũ quá 10%" }
"ĐẠT | cuộn không chậm hơn bản cũ quá 10%" | Out-Host
