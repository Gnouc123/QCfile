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
    [DllImport("shell32.dll")] static extern bool ILRemoveLastID(IntPtr id);
    [DllImport("shell32.dll")] static extern uint ILGetSize(IntPtr id);
    [DllImport("shell32.dll")] static extern bool ILIsEqual(IntPtr a, IntPtr b);
    [DllImport("shell32.dll")] static extern IntPtr ILCombine(IntPtr a, IntPtr b);
    static string Hex(IntPtr id) { var b = new byte[ILGetSize(id)]; Marshal.Copy(id, b, 0, b.Length); return BitConverter.ToString(b).Replace("-", ""); }
    static T Sta<T>(Func<T> f) { T v = default(T); var t = new System.Threading.Thread(() => { CoInitializeEx(IntPtr.Zero, 2); v = f(); }); t.SetApartmentState(System.Threading.ApartmentState.STA); t.Start(); t.Join(); return v; }
    static IntPtr Up(string file) { var id = Id(file); ILRemoveLastID(id); return id; }
    public static string[] Dump(string folder, string file) { return Sta(() => new[] { Hex(Id(folder)), Hex(Up(file)), "bang nhau " + ILIsEqual(Id(folder), Up(file)) }); }
    // file: mã đầy đủ của file. ghep: mã thư mục nối mã con. cha: có danh sách, thư mục lấy từ mã file. con: có danh sách, như app thường.
    public static int Way(string way, string folder, string file) { return Sta(() => {
        var last = new[] { ILFindLastID(Id(file)) };
        if (way == "file") return SHOpenFolderAndSelectItems(Id(file), 0, null, 0);
        if (way == "ghep") return SHOpenFolderAndSelectItems(ILCombine(Id(folder), last[0]), 0, null, 0);
        if (way == "cha") return SHOpenFolderAndSelectItems(Up(file), 1, last, 0);
        return SHOpenFolderAndSelectItems(Id(folder), 1, last, 0);
    }); }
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

# explorer.exe phải đang chạy như trên máy thật.
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep -Seconds 5 }
Stop-Explorers
$homes = @{ cu = (Join-Path $root "cu"); moi = $home1 }
New-Item $homes.cu -ItemType Directory -Force | Out-Null
Copy-Item "ban-cu\qcfile.exe" $homes.cu; Copy-Item "cai-dat\*.cmd" $homes.cu
$say = { param($text) "SO | $text" | Out-Host }
& (Join-Path $home1 "Thay Explorer.cmd") /im
Start-Sleep -Seconds 2
[Te]::Dump($one, (Join-Path $one "Ảnh số 1.bin")) | ForEach-Object { & $say $_ }
$n = 0
foreach ($way in "con", "file", "ghep", "cha", "con", "file", "ghep", "cha") {
    $n = $n % 4 + 1
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $code = [Te]::Way($way, $one, (Join-Path $one "Ảnh số $n.bin")); $ms = $clock.ElapsedMilliseconds
    $want = "5 mục, đang chọn 1 ($n*"
    $end = (Get-Date).AddSeconds(2); while ((Status) -notlike $want -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 20 }
    & $say "$way | $(if ((Status) -like $want) { 'CHỌN' } else { 'KHÔNG' }) | mã $code, gọi $ms ms"
    Start-Sleep -Milliseconds 300
}
[Te]::Dump($one, (Join-Path $one "Ảnh số 1.bin")) | ForEach-Object { & $say $_ }
Stop-App
& (Join-Path $home1 "Tra ve Explorer.cmd") /im
