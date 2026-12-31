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
    public struct Point { public int X, Y; }
    public struct Contrast { public uint Size, Flags; public IntPtr Scheme; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int wide, int high, bool paint);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr w, uint m, IntPtr a, string text);
    [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] static extern IntPtr GetText(IntPtr w, uint m, IntPtr a, StringBuilder text);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr Ask(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w, ref Point at);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern int GetDpiForWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr kind);
    [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] public static extern bool SetScale(uint action, int steps, IntPtr none, uint flags);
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
# Để số đo và ảnh chụp là điểm ảnh thật khi phóng màn hình.
[Gm]::SetThreadDpiAwarenessContext([IntPtr]-4) | Out-Null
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
"che-do-thu=khong`r`ntab=$folder`r`ntab=$second`r`ntab-dang-xem=0`r`ncot=360 130 100 70`r`n" | Set-Content (Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt") -NoNewline -Encoding utf8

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
    tabs = Child "SysTabControl32"; back = Child "Button" $main "Lùi"; list = $list; tree = Child "SysTreeView32"
    head = Child "SysHeader32" $list; status = Child "msctls_statusbar32"; crumbs = Child "ToolbarWindow32"
}
$filter = [Gm]::FindWindowEx($main, (Child "Edit"), "Edit", [NullString]::Value)
function Tap([byte]$Key) { foreach ($up in 0, 2) { [Gm]::keybd_event($Key, 0, $up, [IntPtr]::Zero); Start-Sleep -Milliseconds 30 } }
while ([Gm]::Text($parts.status) -notlike "13 mục*") {
    if ($app.HasExited) { throw "App tắt ngang, mã $('{0:X8}' -f $app.ExitCode)" }
    if ($clock.Elapsed.TotalSeconds -gt 25) { throw "Danh sách chưa đủ 13 mục: $([Gm]::Text($parts.status))" }
    Start-Sleep -Milliseconds 50
}
[Gm]::MoveWindow($main, 10, 10, 1000, 640, $true) | Out-Null
[Gm]::SetForegroundWindow($main) | Out-Null
[Gm]::SetCursorPos(1015, 720) | Out-Null
Tap 36; Tap 40; Tap 40; Tap 40
Start-Sleep -Milliseconds 700

function Place([IntPtr]$Control) {
    $frame = New-Object Gm+Rect; $area = New-Object Gm+Rect
    [Gm]::GetWindowRect($main, [ref]$frame) | Out-Null; [Gm]::GetWindowRect($Control, [ref]$area) | Out-Null
    @{ L = $area.Left - $frame.Left; T = $area.Top - $frame.Top; R = $area.Right - $frame.Left; B = $area.Bottom - $frame.Top }
}
$bad = @()
# Chỗ của từng phần trong vùng trong cửa sổ, so với bảng số đo ở 96 DPI. Lệch 1 điểm là do làm tròn.
function Test-Places([string]$Name) {
    $dpi = [Gm]::GetDpiForWindow($main)
    $zero = New-Object Gm+Point; [Gm]::ClientToScreen($main, [ref]$zero) | Out-Null
    foreach ($item in $places.GetEnumerator()) {
        $control, $want = $item.Value
        $area = New-Object Gm+Rect; [Gm]::GetWindowRect($control, [ref]$area) | Out-Null
        $seen = ($area.Left - $zero.X), ($area.Top - $zero.Y), ($area.Right - $area.Left), ($area.Bottom - $area.Top)
        $need = $want | ForEach-Object { if ($null -eq $_) { $null } else { [Math]::Floor(($_ * $dpi + 48) / 96) } }
        $far = 0..3 | Where-Object { $null -ne $want[$_] -and [Math]::Abs($seen[$_] - $need[$_]) -gt 1 }
        if ($null -ne $far) { $script:bad += "$Name, chỗ của $($item.Key)" }
        "$(if ($null -ne $far) { "LỆCH" } else { "ĐẠT" }) | $Name, $($item.Key): x y rộng cao = $seen, cần $need" | Out-Host
    }
}
function Save-Look([string]$Name, [IntPtr]$Window = $main) {
    $frame = New-Object Gm+Rect
    [Gm]::GetWindowRect($Window, [ref]$frame) | Out-Null
    $image = New-Object Drawing.Bitmap ($frame.Right - $frame.Left), ($frame.Bottom - $frame.Top)
    $graphics = [Drawing.Graphics]::FromImage($image); $dc = $graphics.GetHdc()
    [Gm]::PrintWindow($Window, $dc, 2) | Out-Null
    $graphics.ReleaseHdc($dc); $graphics.Dispose()
    $path = Join-Path $shots "giong-mau-$Name.png"
    $image.Save($path)
    # Phiên làm từ xa đọc được nhật ký nhưng không tải được file: in ảnh ra để xem.
    "::group::Ảnh $Name" | Out-Host
    "ANH|$Name|$([Convert]::ToBase64String([IO.File]::ReadAllBytes($path)))" | Out-Host
    "::endgroup::" | Out-Host
    $image
}
# So từng điểm ảnh với bảng màu. Màu viết RRGGBB.
function Test-Look([string]$Name, [hashtable]$Want) {
    $image = Save-Look $Name
    $p = @{}; foreach ($key in $parts.Keys) { $p[$key] = Place $parts[$key] }
    $box = Place $filter
    $points = @(
        @("dải tab", "back", ($p.tabs.R - 20), ($p.tabs.T + 10)), @("tab đang mở", "card", ($p.tabs.L + 8), ($p.tabs.B - 1)), @("dưới tab đang mở", "card", ($p.tabs.L + 8), $p.tabs.B),
        @("thanh nút", "card", ($p.crumbs.R - 10), ($p.back.T + 8)), @("dưới nút lùi", "card", ($p.back.L + 10), ($p.back.B + 1)),
        @("cột trái", "back", ($p.tree.R - 30), ($p.tree.B - 12)), @("khe kéo", "back", ($p.tree.R + 2), ($p.tree.T + 90)),
        @("danh sách", "card", ($p.list.R - 30), ($p.list.B - 12)), @("đầu cột", "card", ($p.head.R - 30), ($p.head.T + 6)),
        @("vạch đầu cột", "line", ($p.head.R - 30), ($p.head.B - 4)), @("dưới vạch đầu cột", "card", ($p.head.R - 30), ($p.head.B - 2)), @("vạch thanh nút", "line", ($p.crumbs.R - 10), ($p.back.B + 4)), @("dòng trạng thái", "back", ($p.status.R - 60), ($p.status.T + 10)),
        @("góc khung danh sách", "back", ($p.list.L - 5), ($p.list.T - 5)), @("viền trên khung", "line", ($p.list.L + 90), ($p.list.T - 5)), @("viền trái khung", "line", ($p.list.L - 5), ($p.list.T + 90)),
        @("viền phải khung", "line", ($p.list.R + 4), ($p.list.T + 90)), @("viền dưới khung", "line", ($p.list.L + 90), ($p.list.B + 4)), @("trong viền", "card", ($p.list.L - 3), ($p.list.T + 90)),
        @("dòng đang chọn", "selected", ($p.list.L + 4), ($p.head.B + 3 * 26 + 12)), @("dòng chọn chạy hết bề ngang", "selected", ($p.list.R - 4), ($p.head.B + 3 * 26 + 12)),
        @("góc dòng đang chọn", "card", $p.list.L, ($p.head.B + 3 * 26)), @("vạch cột dưới dòng cuối", "card", ($p.list.L + 359), ($p.list.B - 12)), @("dòng sau", "card", ($p.list.R - 4), ($p.head.B + 4 * 26)),
        @("ô tìm", "back", ($box.R - 8), ($box.T + 6)), @("viền ô tìm", "back", ($box.L - 26), ($box.T + 6)), @("ngoài ô tìm", "card", ($box.L - 33), ($box.T + 6))
    )
    foreach ($point in $points) {
        $what, $role, $x, $y = $point
        $color = $image.GetPixel($x, $y)
        $seen = "{0:X2}{1:X2}{2:X2}" -f $color.R, $color.G, $color.B
        $is = if ($seen -eq $Want[$role]) { "ĐẠT" } else { $script:bad += "$Name, $what"; "LỆCH" }
        "$is | $Name, $($what): $seen, cần $($Want[$role])" | Out-Host
    }
    $image.Dispose()
}
$personal = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
function Set-Light([int]$Value) {
    New-Item $personal -Force | Out-Null
    Set-ItemProperty $personal AppsUseLightTheme $Value -Type DWord
    [Gm]::SendMessageW($main, 0x1A, [IntPtr]::Zero, "ImmersiveColorSet") | Out-Null
}
# Trái, trên, rộng, cao; bỏ trống là không so.
$places = [ordered]@{
    "tab" = $parts.tabs, @(6, $null, $null, $null); "nút lùi" = $parts.back, @(8, 41, 28, 28)
    "nút tiến" = (Child "Button" $main "Tiến"), @(39, 41, 28, 28); "nút lên" = (Child "Button" $main "Lên"), @(70, 41, 28, 28)
    "dãy thư mục" = $parts.crumbs, @(104, 41, 537, 28); "ô tìm" = $filter, @(677, $null, 142, $null)
    "nút Lọc" = (Child "Button" $main "Lọc"), @(833, 41, 64, 28); "nút Menu" = (Child "Button" $main "Menu"), @(900, 41, 76, 28)
    "dòng trạng thái" = $parts.status, @(0, 567, 984, 34); "danh sách" = $list, @(219, 87, 752, 475); "đầu cột" = $parts.head, @(219, 87, $null, 33)
    "cột trái" = $parts.tree, @(8, 82, 198, 485)
}
function Send-Command([int]$Index) { [Gm]::Ask($main, 0x111, [IntPtr](100 + $Index), [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 400 }
# Chiều cao một dòng: LVM_APPROXIMATEVIEWRECT của hai dòng trừ của một dòng.
function Test-Row([string]$Name, [int]$Need) {
    $total = foreach ($rows in 1, 2) { ([long][Gm]::Ask($list, 0x1040, [IntPtr]$rows, [IntPtr]-1) -shr 16) -band 0xFFFF }
    $seen = $total[1] - $total[0]
    if ($seen -ne $Need) { $script:bad += "cao dòng $Name" }
    "$(if ($seen -eq $Need) { "ĐẠT" } else { "LỆCH" }) | cao dòng $($Name): $seen, cần $Need" | Out-Host
}
Test-Places "100%"
Test-Row "icon nhỏ" 26
# Windows có thể không nhận đúng số đã đặt cho cây.
foreach ($item in @("cao mục cột trái", 0x111C, 26), @("thụt mỗi cấp ở cột trái", 0x1106, 10)) {
    $seen = [int][Gm]::Ask($parts.tree, $item[1], [IntPtr]::Zero, [IntPtr]::Zero)
    if ($seen -ne $item[2]) { $bad += $item[0] }
    "$(if ($seen -eq $item[2]) { "ĐẠT" } else { "LỆCH" }) | $($item[0]): $seen, cần $($item[2])" | Out-Host
}
$light = @{ back = "F1F3F6"; card = "FFFFFF"; line = "E1E5EA"; selected = "DCE9F8" }
Test-Look "sang" $light
# Con trỏ gõ ở ô tìm, chuột chỉ vào tab thứ hai.
$zero = New-Object Gm+Point; [Gm]::ClientToScreen($main, [ref]$zero) | Out-Null
[Gm]::SetForegroundWindow($main) | Out-Null
[Gm]::keybd_event(17, 0, 0, [IntPtr]::Zero); Tap 70; [Gm]::keybd_event(17, 0, 2, [IntPtr]::Zero)
[Gm]::SetCursorPos($zero.X + 130, $zero.Y + 20) | Out-Null
Start-Sleep -Milliseconds 500
(Save-Look "trang-thai").Dispose()
Tap 27
# Chuột chỉ vào dòng thứ tám, rồi mở ô đổi tên, rồi icon vừa và to.
[Gm]::SetCursorPos($zero.X + 400, $zero.Y + 120 + 7 * 26 + 12) | Out-Null
# Mở ổ C: để mục đó ở cột trái thành mục đang mở, chuột chỉ vào tiêu đề nhóm; rồi quay lại.
Send-Command 2; [Gm]::SetCursorPos($zero.X + 100, $zero.Y + 95) | Out-Null; Start-Sleep -Milliseconds 700
(Save-Look "cot-trai").Dispose()
Send-Command 0; Start-Sleep -Milliseconds 700
[Gm]::SetCursorPos($zero.X + 400, $zero.Y + 120 + 7 * 26 + 12) | Out-Null
Tap 36; Tap 40; Tap 40; Tap 40
Send-Command 20; (Save-Look "doi-ten").Dispose(); Tap 27
Send-Command 41; Test-Row "icon vừa" 44
Send-Command 42; Test-Row "icon to" 60; (Save-Look "icon-to").Dispose()
Send-Command 40; [Gm]::SetCursorPos(1015, 720) | Out-Null; Start-Sleep -Milliseconds 300
Set-Light 0; Start-Sleep -Milliseconds 600
Test-Look "toi" @{ back = "1E2125"; card = "282C31"; line = "383D44"; selected = "2B4562" }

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
Test-Look "tuong-phan-cao" @{ back = $window; card = $window; line = $text; selected = (System-Color 13) }
[Gm]::SetContrast($false) | Out-Null
Set-Light 1; Start-Sleep -Seconds 3
Test-Look "sang-tro-lai" $light

# Phóng màn hình lên 125% rồi 150% khi app đang mở. SPI_SETLOGICALDPIOVERRIDE nhận số nấc so với cỡ gốc.
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force } catch { "Không đổi được độ phân giải: $_" | Out-Host }
foreach ($scale in @(1, 120, "125%"), @(2, 144, "150%")) {
    [Gm]::SetScale(0x9F, $scale[0], [IntPtr]::Zero, 1) | Out-Null
    Start-Sleep -Seconds 2
    $dpi = [Gm]::GetDpiForWindow($main)
    if ($dpi -ne $scale[1]) { "ĐO | máy ảo không phóng được $($scale[2]): vẫn $dpi DPI" | Out-Host; continue }
    # Viền cửa sổ cũng to theo, nên hỏi phần viền rồi mới cộng vào.
    $frame = New-Object Gm+Rect; $area = New-Object Gm+Rect
    [Gm]::GetWindowRect($main, [ref]$frame) | Out-Null; [Gm]::GetClientRect($main, [ref]$area) | Out-Null
    $wide = [Math]::Round(984 * $dpi / 96) + $frame.Right - $frame.Left - $area.Right
    $high = [Math]::Round(601 * $dpi / 96) + $frame.Bottom - $frame.Top - $area.Bottom
    [Gm]::MoveWindow($main, 10, 10, $wide, $high, $true) | Out-Null
    Start-Sleep -Milliseconds 700
    Test-Places $scale[2]
    Test-Row $scale[2] ([Math]::Floor((26 * $dpi + 48) / 96))
    (Save-Look "phong-$dpi").Dispose()
}
[Gm]::SetScale(0x9F, 0, [IntPtr]::Zero, 1) | Out-Null

$app.CloseMainWindow() | Out-Null
if (-not $app.WaitForExit(8000)) { throw "Đóng cửa sổ mà app không thoát" }
if ($app.ExitCode -ne 0) { throw "Mã thoát $($app.ExitCode)" }

# Mở lại với nhóm theo loại và khung xem trước, rồi mở hộp Đổi tên hàng loạt, ở cả hai nền.
foreach ($light in 1, 0) {
    Set-ItemProperty $personal AppsUseLightTheme $light -Type DWord
    $tone = if ($light) { "sang" } else { "toi" }
    "che-do-thu=khong`r`ntab=$folder`r`ncot=360 130 100 70`r`nnhom-theo=loai`r`nxem-truoc=co`r`n" | Set-Content (Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt") -NoNewline -Encoding utf8
    $app = Start-Process (Resolve-Path $Exe).Path -PassThru
    $clock.Restart()
    while ($app.MainWindowHandle -eq 0) { if ($clock.Elapsed.TotalSeconds -gt 15) { throw "Không thấy cửa sổ" }; Start-Sleep -Milliseconds 20; $app.Refresh() }
    $main = $app.MainWindowHandle
    while ([Gm]::Text((Child "msctls_statusbar32")) -notlike "13 mục*") { if ($clock.Elapsed.TotalSeconds -gt 25) { throw "Danh sách chưa đủ 13 mục" }; Start-Sleep -Milliseconds 50 }
    [Gm]::MoveWindow($main, 10, 10, 1000, 640, $true) | Out-Null
    [Gm]::SetForegroundWindow($main) | Out-Null
    Tap 36; Tap 40; Tap 40; Start-Sleep -Milliseconds 900
    (Save-Look "nhom-$tone").Dispose()
    Send-Command 31
    [Gm]::PostMessageW($main, 0x111, [IntPtr]120, [IntPtr]::Zero) | Out-Null
    $clock.Restart()
    while (($box = [Gm]::FindWindow("QCfileBatch", [NullString]::Value)) -eq [IntPtr]::Zero) { if ($clock.Elapsed.TotalSeconds -gt 8) { throw "Không mở được hộp Đổi tên hàng loạt" }; Start-Sleep -Milliseconds 50 }
    Start-Sleep -Milliseconds 400
    foreach ($key in 65, 66) { Tap $key }
    Start-Sleep -Milliseconds 300
    (Save-Look "doi-ten-nhieu-$tone" $box).Dispose()
    [Gm]::PostMessageW($box, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    Start-Sleep -Milliseconds 300
    $app.CloseMainWindow() | Out-Null
    if (-not $app.WaitForExit(8000) -or $app.ExitCode -ne 0) { throw "App không đóng êm sau khi mở hộp đổi tên" }
}
Set-ItemProperty $personal AppsUseLightTheme 1 -Type DWord
if ($bad) { throw "Chưa đúng: $($bad -join '; ')" }
