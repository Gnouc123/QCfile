# QCfile thay phần quản lý file của Explorer: This PC, Thùng rác, thư mục, nút "Hiện trong thư mục".
# Có sửa registry của người dùng: chỉ chạy trên CI.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qcfile.exe")
$ErrorActionPreference = "Stop"
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Remove-Item Env:QCFILE_DU_LIEU -ErrorAction SilentlyContinue
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Te {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr Send(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] public static extern IntPtr GetText(IntPtr w, uint m, IntPtr a, StringBuilder text);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("ole32.dll")] static extern int CoInitializeEx(IntPtr r, int f);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)] static extern void SHParseDisplayName(string name, IntPtr ctx, out IntPtr id, uint ask, out uint got);
    [DllImport("shell32.dll")] static extern IntPtr ILFindLastID(IntPtr id);
    [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr folder, uint count, IntPtr[] items, uint flags);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] static extern IntPtr Style(IntPtr w, int which);
    // Đang hiện và không còn kiểu trong suốt.
    public static bool IsClear(IntPtr w) { return IsWindowVisible(w) && ((long)Style(w, -20) & 0x80000) == 0; }
    public static string Text(IntPtr w) { var b = new StringBuilder(4000); GetText(w, 13, (IntPtr)4000, b); return b.ToString(); }
    // Không kèm danh sách: mã đầy đủ của chính file đó, như QCsearch.
    public static int RevealOne(string file) {
        int code = 0;
        var t = new System.Threading.Thread(() => { CoInitializeEx(IntPtr.Zero, 2); code = SHOpenFolderAndSelectItems(Id(file), 0, null, 0); });
        t.SetApartmentState(System.Threading.ApartmentState.STA); t.Start(); t.Join(); return code;
    }
    static IntPtr Id(string path) { IntPtr id; uint got; SHParseDisplayName(path, IntPtr.Zero, out id, 0, out got); return id; }
    // `full`: đưa mã đầy đủ thay vì mã con, như Chrome và Edge.
    public static int Reveal(string folder, string[] files, bool full = false) {
        int code = 0;
        var t = new System.Threading.Thread(() => {
            CoInitializeEx(IntPtr.Zero, 2);
            var ids = new List<IntPtr>(); foreach (var f in files) ids.Add(full ? Id(f) : ILFindLastID(Id(f)));
            code = SHOpenFolderAndSelectItems(Id(folder), (uint)ids.Count, ids.ToArray(), 0);
        });
        t.SetApartmentState(System.Threading.ApartmentState.STA); t.Start(); t.Join(); return code;
    }
}
"@
$root = Join-Path $env:RUNNER_TEMP "thay explorer"
$home1 = Join-Path $root "QC file"; $one = Join-Path $root "Thư mục Một"; $two = Join-Path $root "hai, có dấu phẩy"
New-Item $home1, $one, $two -ItemType Directory -Force | Out-Null
Copy-Item $Exe (Join-Path $home1 "qcfile.exe")
Copy-Item "cai-dat\*.cmd" $home1
foreach ($size in 1..5) { [IO.File]::WriteAllBytes((Join-Path $one "Ảnh số $size.bin"), (New-Object byte[] ($size * 1024))); [IO.File]::WriteAllBytes((Join-Path $two "b$size.bin"), (New-Object byte[] ($size * 10240))) }

$many = Join-Path $root "nhiều"; New-Item $many -ItemType Directory -Force | Out-Null
foreach ($n in 1..3000) { [IO.File]::WriteAllText((Join-Path $many ("f{0:d4}.txt" -f $n)), "") }
$zip = Join-Path $root "nén.zip"; Compress-Archive (Join-Path $two "*") $zip -Force

function Main { [Te]::FindWindow("QCfileWindow", [NullString]::Value) }
function Child([string]$Class) { [Te]::FindWindowEx((Main), [IntPtr]::Zero, $Class, [NullString]::Value) }
function Status { [Te]::Text((Child "msctls_statusbar32")) }
function Title { [Te]::Text((Main)) }
function Tabs { [int][Te]::Send((Child "SysTabControl32"), 0x1304, [IntPtr]0, [IntPtr]0) }
function Explorers { @((New-Object -ComObject Shell.Application).Windows() | Where-Object { $_.FullName -like "*explorer.exe" }).Count }
function See { "cửa sổ $(Main), tiêu đề '$(Title)', trạng thái '$(Status)', $(Tabs) tab, $(Explorers) cửa sổ Explorer" }
$failed = @()
function Check([string]$What, [scriptblock]$Do, [scriptblock]$Test, [int]$Seconds = 12) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try { & $Do } catch { "   lỗi khi gọi: $_" | Out-Host }
    $called = $clock.ElapsedMilliseconds
    while (-not (& $Test)) {
        if ($clock.Elapsed.TotalSeconds -gt $Seconds) { "LỖI | ${What}: $(See)" | Out-Host; $script:failed += $What; Stop-Explorers; return }
        Start-Sleep -Milliseconds 40
    }
    "ĐẠT | $What (gọi $called ms, xong $($clock.ElapsedMilliseconds) ms): $(See)" | Out-Host
}
function Stop-Explorers { (New-Object -ComObject Shell.Application).Windows() | Where-Object { $_.FullName -like "*explorer.exe" } | ForEach-Object { $_.Quit() }; Start-Sleep -Milliseconds 500 }
function Stop-App { if ((Main) -ne [IntPtr]::Zero) { [Te]::PostMessageW((Main), 0x10, [IntPtr]0, [IntPtr]0) | Out-Null }; $end = (Get-Date).AddSeconds(8); while ((Apps).Count -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 100 } }
# Tiến trình canh chạy suốt, không tính là app đang mở.
function Watcher { @(Get-Process qcfile -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like "*--canh*" }) }
function Apps { , @(Get-Process qcfile -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -notlike "*--canh*" }) }
function Shown { -not ((New-Object -ComObject Shell.Application).Windows() | Where-Object { $_.FullName -like "*explorer.exe" -and -not [Te]::IsClear([IntPtr]$_.HWND) }) }
function Verb([string]$Name) { (New-Object -ComObject Shell.Application).NameSpace(0).ParseName($Name).InvokeVerb() }

# Mọi lời gọi explorer.exe trong file này là cố ý: đóng vai app khác gọi nó, để thử phần canh.
# explorer.exe phải đang chạy như trên máy thật.
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep -Seconds 5 }
# Cửa sổ còn lại của bài thử kéo thả.
Stop-Explorers
# Chỉ đếm lệnh mở; Windows còn tự nhớ tên của mọi app đã chạy ở MuiCache.
function Keys { @(reg query HKCU\Software\Classes /s /ve /f qcfile.exe 2>$null | Select-String "qcfile.exe").Count }
$before = Keys
function Run-Value { (Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -ErrorAction SilentlyContinue).QCfile }
# Cửa sổ có từ trước khi canh thì phải để yên.
Start-Process explorer.exe "`"$one`""; Start-Sleep -Seconds 4
& (Join-Path $home1 "Thay Explorer.cmd") /im
if ($LASTEXITCODE) { throw "Thay Explorer.cmd lỗi" }
if ((Run-Value) -ne "`"$(Join-Path $home1 'qcfile.exe')`" --canh") { throw "Lệnh tự chạy sai: $(Run-Value)" }
if ((Keys) -ne $before + 5) { throw "Đếm được $(Keys) lệnh, trước đó $before" }
try {
    Check "Có tiến trình canh, cửa sổ mở từ trước được để yên" { Start-Sleep -Seconds 2 } { (Watcher).Count -eq 1 -and (Explorers) -eq 1 -and (Shown) }
    Stop-Explorers
    Check "Hiện trong thư mục khi QCfile chưa mở" { "   mã $([Te]::Reveal($one, @((Join-Path $one 'Ảnh số 3.bin'))))" | Out-Host } { (Title) -like "Thư mục Một*" -and (Status) -like "5 mục, đang chọn 1 (3*" -and (Explorers) -eq 0 }
    Check "Hiện trong thư mục khác, chọn hai file" { [Te]::Reveal($two, @((Join-Path $two "b1.bin"), (Join-Path $two "b4.bin"))) | Out-Null } { (Title) -like "hai, có dấu phẩy*" -and (Status) -like "5 mục, đang chọn 2 (50*" -and (Explorers) -eq 0 }
    $tabs = Tabs
    Check "Hiện lại thư mục đã mở thì dùng lại tab" { [Te]::Reveal($one, @((Join-Path $one "Ảnh số 5.bin"))) | Out-Null } { (Title) -like "Thư mục Một*" -and (Status) -like "5 mục, đang chọn 1 (5*" -and (Tabs) -eq $tabs -and (Explorers) -eq 0 }
    Check "Bấm liền file khác trong cùng thư mục" { [Te]::Reveal($one, @((Join-Path $one "Ảnh số 2.bin"))) | Out-Null } { (Status) -like "5 mục, đang chọn 1 (2*" -and (Tabs) -eq $tabs -and (Explorers) -eq 0 }
    Check "Hiện trong thư mục theo cách của Chrome, Edge" { [Te]::Reveal($two, @((Join-Path $two "b2.bin")), $true) | Out-Null } { (Title) -like "hai, có dấu phẩy*" -and (Status) -like "5 mục, đang chọn 1 (20*" -and (Explorers) -eq 0 }
    Check "Hiện trong thư mục theo cách của QCsearch" { "   mã $([Te]::RevealOne((Join-Path $one "Ảnh số 1.bin")))" | Out-Host } { (Title) -like "Thư mục Một*" -and (Status) -like "5 mục, đang chọn 1 (1*" -and (Explorers) -eq 0 }
    Stop-App
    Check "Theo cách của QCsearch khi QCfile chưa mở" { "   mã $([Te]::RevealOne((Join-Path $two "b3.bin")))" | Out-Host } { (Title) -like "hai, có dấu phẩy*" -and (Status) -like "5 mục, đang chọn 1 (30*" -and (Explorers) -eq 0 }
    # Máy ảo nào có hai mã cho một thư mục thì lời gọi này đi đường ghi tên lại (xem `AGAIN` ở opener.rs).
    foreach ($n in 1..5) {
        Check "QCsearch bấm liền, lượt $n" { "   mã $([Te]::RevealOne((Join-Path $one "Ảnh số $n.bin")))" | Out-Host } { (Title) -like "Thư mục Một*" -and (Status) -like "5 mục, đang chọn 1 ($n*" -and (Explorers) -eq 0 }
        Stop-App
        Check "QCsearch gọi khi QCfile chưa mở, lượt $n" { "   mã $([Te]::RevealOne((Join-Path $two "b$n.bin")))" | Out-Host } { (Title) -like "hai, có dấu phẩy*" -and (Status) -like "5 mục, đang chọn 1 ($($n)0*" -and (Explorers) -eq 0 }
    }
    Stop-App
    Check "Theo cách của Chrome, Edge khi QCfile chưa mở" { [Te]::Reveal($one, @((Join-Path $one "Ảnh số 4.bin")), $true) | Out-Null } { (Title) -like "Thư mục Một*" -and (Status) -like "5 mục, đang chọn 1 (4*" -and (Explorers) -eq 0 }
    Check "Mở This PC như bấm đúp trên màn hình nền" { Verb "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}" } { (Title) -like "This PC*" -and (Explorers) -eq 0 }
    Check "Mở Thùng rác như bấm đúp trên màn hình nền" { Verb "::{645FF040-5081-101B-9F08-00AA002F954E}" } { (Title) -like "Thùng rác*" -and (Explorers) -eq 0 }
    Check "Lệnh start mở This PC" { Start-Process "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}" } { (Title) -like "This PC*" -and (Explorers) -eq 0 }
    Check "Mở thư mục" { Start-Process $two } { (Title) -like "hai, có dấu phẩy*" -and (Explorers) -eq 0 }
    Check "Mở ổ đĩa" { Start-Process "C:\" } { (Title) -like "C:*" -and (Explorers) -eq 0 }
    Check "Tiến trình phụ tự thoát, chỉ còn cửa sổ chính" { } { (Apps).Count -eq 1 }
    Check "Mở lại ngay lúc app đang thoát" { [Te]::PostMessageW((Main), 0x10, [IntPtr]0, [IntPtr]0) | Out-Null; Start-Process $one } { (Title) -like "Thư mục Một*" }
    Start-Sleep -Seconds 6
    # App gọi thẳng explorer.exe: tiến trình canh chuyển sang QCfile.
    $front = { [Te]::GetForegroundWindow() -eq (Main) -and (Explorers) -eq 0 }
    function Pick([string]$Path) { Start-Process explorer.exe "/select,`"$Path`"" }
    Check "explorer /select khi QCfile đang mở" { Pick (Join-Path $two "b3.bin") } { (Title) -like "hai, có dấu phẩy*" -and (Status) -like "5 mục, đang chọn 1 (30*" -and (& $front) }
    # Gọi ngay lúc cửa sổ Explorer trước còn đang đóng: Explorer có thể bỏ qua lời gọi này.
    $tabs = Tabs
    Check "explorer /select file khác, dùng lại tab" { Pick (Join-Path $two "b1.bin") } { (Status) -like "5 mục, đang chọn 1 (10*" -and (Tabs) -eq $tabs -and (& $front) }
    Stop-App
    Check "explorer /select khi QCfile chưa mở" { Pick (Join-Path $one "Ảnh số 4.bin") } { (Title) -like "Thư mục Một*" -and (Status) -like "5 mục, đang chọn 1 (4*" -and (& $front) }
    Start-Sleep -Seconds 2
    Check "explorer /select trong thư mục 3000 file" { Pick (Join-Path $many "f2999.txt") } { (Title) -like "nhiều*" -and (Status) -like "3*000 mục, đang chọn 1 *" -and (& $front) }
    Start-Sleep -Seconds 2
    Check "explorer với dấu nháy quanh cả /select" { Start-Process explorer.exe "`"/select,$(Join-Path $one 'Ảnh số 2.bin')`"" } { (Title) -like "Thư mục Một*" -and (Status) -like "5 mục, đang chọn 1 (2*" -and (& $front) }
    Start-Sleep -Seconds 2
    Check "explorer mở thư mục" { Start-Process explorer.exe "`"$two`"" } { (Title) -like "hai, có dấu phẩy*" -and (Status) -eq "5 mục" -and (& $front) }
    Check "explorer mở This PC" { Start-Process explorer.exe "shell:MyComputerFolder" } { (Title) -like "This PC*" -and (& $front) }
    Stop-App
    Check "Ba lần gọi liền nhau khi QCfile chưa mở" { Pick (Join-Path $one "Ảnh số 1.bin"); Pick (Join-Path $two "b2.bin"); Pick (Join-Path $many "f0001.txt") } { (Tabs) -ge 3 -and (Explorers) -eq 0 -and (Apps).Count -eq 1 } 20
    # Phiên cũ mở lại đã có sẵn từ 3 tab, nên bài trên có thể đạt khi hai lần gọi sau còn đang tới.
    Start-Sleep -Seconds 3
    Check "explorer mở This PC lần nữa" { Start-Process explorer.exe "shell:MyComputerFolder" } { (Title) -like "This PC*" -and (& $front) }
    # Nơi QCfile không mở được: cửa sổ Explorer phải còn và hiện rõ như thường.
    foreach ($place in @("shell:ControlPanelFolder"), @("`"$zip`""), @("shell:::{679F85CB-0220-4080-B29B-5540CC05AAB6}")) {
        Check "Trả lại cửa sổ Explorer: $place" { Start-Process explorer.exe $place; Start-Sleep -Seconds 3 } { (Explorers) -eq 1 -and (Shown) -and (Title) -like "This PC*" }
        Stop-Explorers
    }
    $watcher = Watcher
    if ($watcher.Count -ne 1) { $failed += "Có $($watcher.Count) tiến trình canh" }
    Start-Sleep -Seconds 1
    $watcher[0].Refresh(); $cpu = $watcher[0].TotalProcessorTime.TotalMilliseconds; Start-Sleep -Seconds 5; $watcher[0].Refresh()
    "ĐO | tiến trình canh: $($watcher[0].TotalProcessorTime.TotalMilliseconds - $cpu) ms CPU trong 5 giây rảnh, cả bài thử $($watcher[0].TotalProcessorTime.TotalMilliseconds) ms; RAM riêng $([math]::Round($watcher[0].PrivateMemorySize64 / 1MB, 1)) MB, đang chiếm $([math]::Round($watcher[0].WorkingSet64 / 1MB, 1)) MB" | Out-Host
    # Explorer chết rồi chạy lại thì vẫn chuyển được.
    Get-Process explorer | Stop-Process -Force; Start-Sleep -Seconds 4
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep -Seconds 5 }
    Check "Sau khi Explorer chạy lại" { Pick (Join-Path $two "b5.bin") } { (Title) -like "hai, có dấu phẩy*" -and (Status) -like "5 mục, đang chọn 1 (50*" -and (Explorers) -eq 0 } 20
    Stop-App
    & (Join-Path $home1 "Tra ve Explorer.cmd") /im
    if ((Keys) -ne $before) { $failed += "Còn khóa sau khi trả về"; reg query HKCU\Software\Classes /s /f qcfile | Out-Host }
    if (Run-Value) { $failed += "Còn lệnh tự chạy sau khi trả về" }
    if (Get-Process qcfile -ErrorAction SilentlyContinue) { $failed += "Còn tiến trình sau khi trả về" }
    Check "Trả về thì explorer /select ra Explorer" { Start-Process explorer.exe "/select,`"$(Join-Path $two 'b3.bin')`""; Start-Sleep -Seconds 3 } { (Explorers) -eq 1 -and (Shown) -and (Main) -eq [IntPtr]::Zero }
    Stop-Explorers
    Check "Trả về thì Explorer hiện file" { [Te]::Reveal($one, @((Join-Path $one "Ảnh số 3.bin"))) | Out-Null } { (Explorers) -ge 1 -and (Main) -eq [IntPtr]::Zero } 20
    Stop-Explorers
} finally {
    & (Join-Path $home1 "Tra ve Explorer.cmd") /im
    Get-Process qcfile -ErrorAction SilentlyContinue | Stop-Process -Force
}
if ($failed) { throw "Lỗi: $($failed -join '; ')" }
