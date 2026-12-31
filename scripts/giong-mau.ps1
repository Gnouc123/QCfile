# Chụp cửa sổ cạnh ảnh mẫu và dò màu từng phần ở ba chế độ: sáng, tối, tương phản cao.
# Có đổi giao diện của Windows và tạo thư mục ở gốc ổ C: chỉ chạy trên CI.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qcfile.exe", [string]$Out = "shots")
$ErrorActionPreference = "Stop"
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Gm {
    public struct Rect { public int Left, Top, Right, Bottom; }
    public struct Contrast { public uint Size, Flags; public IntPtr Scheme; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int wide, int high, bool paint);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr w, uint m, IntPtr a, string text);
    [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] static extern IntPtr GetText(IntPtr w, uint m, IntPtr a, StringBuilder text);
    [DllImport("user32.dll")] public static extern uint GetSysColor(int index);
    [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process, uint kind);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfoW(uint action, uint size, ref Contrast value, uint flags);
    public static string Text(IntPtr w) { var b = new StringBuilder(600); GetText(w, 13, (IntPtr)600, b); return b.ToString(); }
    public static bool SetContrast(bool on) {
        var value = new Contrast { Flags = on ? 0x7Fu : 0x7Eu, Scheme = Marshal.StringToHGlobalUni("High Contrast Black") };
        value.Size = (uint)Marshal.SizeOf(value);
        return SystemParametersInfoW(0x43, value.Size, ref value, 3);
    }
}
"@
New-Item $Out -ItemType Directory -Force | Out-Null
$shots = (Resolve-Path $Out).Path
$folder = "C:\Công việc"
$second = "C:\Tải về"
if ((Test-Path $folder) -or (Test-Path $second)) { throw "Thư mục giả đã có sẵn" }
New-Item $folder, $second -ItemType Directory | Out-Null
# Tên, cỡ và ngày bịa, giống ảnh mẫu.
foreach ($line in "Ảnh chuyến đi|29/12/2026 12:45", "Biên bản họp|29/12/2026 12:45", "Hóa đơn 2026|27/12/2026 08:30",
    "Báo cáo tháng 12.xlsx|28/12/2026 16:20|48026", "Chương trình họp.docx|27/12/2026 21:05|47002", "Danh sách khách mời.xlsx|24/12/2026 09:12|132096",
    "Đơn đề nghị.docx|18/12/2026 11:32|39322", "Ghi chú.txt|29/12/2026 07:45|1229", "Kế hoạch quý 4.xlsx|19/12/2026 17:05|90317",
    "Phiếu thu 0412.pdf|22/12/2026 14:40|310272", "Quy trình chung.pdf|30/11/2026 08:15|2411725", "Sao lưu.zip|15/12/2026 22:10|8808038",
    "Tiêu chuẩn in ấn.pdf|12/12/2026 09:50|1153434") {
    $name, $time, $size = $line -split "\|"
    $path = Join-Path $folder $name
    if ($size) { $file = [IO.File]::Create($path); $file.SetLength([long]$size); $file.Close() } else { New-Item $path -ItemType Directory | Out-Null }
    (Get-Item $path).LastWriteTime = [datetime]::ParseExact($time, "dd/MM/yyyy HH:mm", [cultureinfo]::InvariantCulture)
}
$env:QCFILE_DU_LIEU = Join-Path $env:RUNNER_TEMP "giong-mau"
New-Item $env:QCFILE_DU_LIEU -ItemType Directory -Force | Out-Null
"tab=$folder`r`ntab=$second`r`ntab-dang-xem=0`r`ncot=360 130 100 70`r`n" | Set-Content (Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt") -NoNewline -Encoding utf8

$app = Start-Process (Resolve-Path $Exe).Path -PassThru
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($app.MainWindowHandle -eq 0) {
    if ($clock.Elapsed.TotalSeconds -gt 15) { throw "Không thấy cửa sổ" }
    Start-Sleep -Milliseconds 20; $app.Refresh()
}
$main = $app.MainWindowHandle
function Child([string]$Class, [IntPtr]$Parent = $main, [string]$Title = [NullString]::Value) { [Gm]::FindWindowEx($Parent, [IntPtr]::Zero, $Class, $Title) }
$list = Child "SysListView32"
$parts = @{
    tabs = Child "SysTabControl32"; back = Child "Button" $main "◀"; list = $list; tree = Child "SysTreeView32"
    head = Child "SysHeader32" $list; status = Child "msctls_statusbar32"; crumbs = Child "ToolbarWindow32"
}
$filter = [Gm]::FindWindowEx($main, (Child "Edit"), "Edit", [NullString]::Value)
function Tap([byte]$Key) { foreach ($up in 0, 2) { [Gm]::keybd_event($Key, 0, $up, [IntPtr]::Zero); Start-Sleep -Milliseconds 30 } }
while ([Gm]::Text($parts.status) -notlike "13 mục*") {
    if ($clock.Elapsed.TotalSeconds -gt 25) { throw "Danh sách chưa đủ 13 mục: $([Gm]::Text($parts.status))" }
    Start-Sleep -Milliseconds 50
}
[Gm]::MoveWindow($main, 10, 10, 1000, 640, $true) | Out-Null
[Gm]::SetForegroundWindow($main) | Out-Null
Tap 36; Tap 40; Tap 40; Tap 40
Start-Sleep -Milliseconds 700

function Place([IntPtr]$Control) {
    $frame = New-Object Gm+Rect; $area = New-Object Gm+Rect
    [Gm]::GetWindowRect($main, [ref]$frame) | Out-Null; [Gm]::GetWindowRect($Control, [ref]$area) | Out-Null
    @{ L = $area.Left - $frame.Left; T = $area.Top - $frame.Top; R = $area.Right - $frame.Left; B = $area.Bottom - $frame.Top }
}
$bad = @()
# So từng điểm ảnh với bảng màu. Màu viết RRGGBB.
function Test-Look([string]$Name, [hashtable]$Want) {
    $frame = New-Object Gm+Rect
    [Gm]::GetWindowRect($main, [ref]$frame) | Out-Null
    $image = New-Object Drawing.Bitmap ($frame.Right - $frame.Left), ($frame.Bottom - $frame.Top)
    $graphics = [Drawing.Graphics]::FromImage($image); $dc = $graphics.GetHdc()
    [Gm]::PrintWindow($main, $dc, 2) | Out-Null
    $graphics.ReleaseHdc($dc)
    $path = Join-Path $shots "giong-mau-$Name.png"
    $image.Save($path)
    $p = @{}; foreach ($key in $parts.Keys) { $p[$key] = Place $parts[$key] }
    $box = Place $filter
    $points = @(
        @("dải tab", "back", ($p.tabs.R - 20), ($p.tabs.T + 10)), @("tab đang mở", "card", ($p.tabs.L + 14), ($p.tabs.B - 4)),
        @("thanh nút", "card", ($p.crumbs.R - 10), ($p.back.T + 8)), @("dưới nút lùi", "card", ($p.back.L + 10), ($p.back.B + 1)),
        @("cột trái", "back", ($p.tree.R - 30), ($p.tree.B - 12)), @("khe kéo", "back", ($p.tree.R + 2), ($p.tree.T + 90)),
        @("danh sách", "card", ($p.list.R - 30), ($p.list.B - 12)), @("đầu cột", "card", ($p.head.R - 30), ($p.head.T + 6)),
        @("vạch đầu cột", "line", ($p.head.R - 30), ($p.head.B - 1)), @("dòng trạng thái", "back", ($p.status.R - 60), ($p.status.T + 10)),
        @("ô tìm", "back", ($box.R - 8), ($box.T + 6))
    )
    foreach ($point in $points) {
        $what, $role, $x, $y = $point
        $color = $image.GetPixel($x, $y)
        $seen = "{0:X2}{1:X2}{2:X2}" -f $color.R, $color.G, $color.B
        $is = if ($seen -eq $Want[$role]) { "ĐẠT" } else { $script:bad += "$Name, $what"; "LỆCH" }
        "$is | $Name, $($what): $seen, cần $($Want[$role])" | Out-Host
    }
    $image.Dispose(); $graphics.Dispose()
    # Phiên làm từ xa đọc được nhật ký nhưng không tải được file: in ảnh ra để xem.
    "::group::Ảnh $Name" | Out-Host
    "ANH|$Name|$([Convert]::ToBase64String([IO.File]::ReadAllBytes($path)))" | Out-Host
    "::endgroup::" | Out-Host
}
$personal = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
function Set-Light([int]$Value) {
    New-Item $personal -Force | Out-Null
    Set-ItemProperty $personal AppsUseLightTheme $Value -Type DWord
    [Gm]::SendMessageW($main, 0x1A, [IntPtr]::Zero, "ImmersiveColorSet") | Out-Null
}
$light = @{ back = "F1F3F6"; card = "FFFFFF"; line = "E1E5EA" }
Test-Look "sang" $light
Set-Light 0; Start-Sleep -Milliseconds 600
Test-Look "toi" @{ back = "1E2125"; card = "282C31"; line = "383D44" }

# Đổi qua lại 50 lần không được giữ thêm phông, chổi hay ảnh.
Set-Light 1; Set-Light 0; Start-Sleep -Milliseconds 300
$before = [Gm]::GetGuiResources($app.Handle, 0)
foreach ($time in 1..25) { Set-Light 1; Set-Light 0 }
Start-Sleep -Milliseconds 300
$after = [Gm]::GetGuiResources($app.Handle, 0)
"ĐO | đối tượng GDI trước và sau 50 lần đổi màu: $before, $after" | Out-Host
if ($after -gt $before + 5) { $bad += "giữ lại đối tượng GDI" }

if (-not [Gm]::SetContrast($true)) { throw "Không bật được tương phản cao" }
Start-Sleep -Seconds 3
function System-Color([int]$Index) { $c = [Gm]::GetSysColor($Index); "{0:X2}{1:X2}{2:X2}" -f ($c -band 255), (($c -shr 8) -band 255), (($c -shr 16) -band 255) }
$window = System-Color 5; $text = System-Color 8
"ĐO | màu của Windows lúc tương phản cao: nền $window, chữ $text" | Out-Host
if ($window -eq "FFFFFF") { $bad += "Windows chưa đổi sang nền đen" }
Test-Look "tuong-phan-cao" @{ back = $window; card = $window; line = $text }
[Gm]::SetContrast($false) | Out-Null
Set-Light 1; Start-Sleep -Seconds 3
Test-Look "sang-tro-lai" $light

$app.CloseMainWindow() | Out-Null
if (-not $app.WaitForExit(8000)) { throw "Đóng cửa sổ mà app không thoát" }
if ($app.ExitCode -ne 0) { throw "Mã thoát $($app.ExitCode)" }
if ($bad) { throw "Chưa đúng: $($bad -join '; ')" }
