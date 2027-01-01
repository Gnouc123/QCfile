# QCfile khi Windows không có Explorer làm giao diện, và lệnh --chon ở cả hai trường hợp.
# Có tắt Explorer và sửa registry: chỉ chạy trên CI.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qcfile.exe")
$ErrorActionPreference = "Stop"
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Remove-Item Env:QCFILE_DU_LIEU -ErrorAction SilentlyContinue
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Kx {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] static extern IntPtr Style(IntPtr w, int which);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr Send(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] static extern IntPtr GetText(IntPtr w, uint m, IntPtr a, StringBuilder text);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] public static extern uint GetShortPathNameW(string path, StringBuilder text, uint size);
    [DllImport("ole32.dll")] static extern int CoInitializeEx(IntPtr r, int f);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)] static extern void SHParseDisplayName(string name, IntPtr ctx, out IntPtr id, uint ask, out uint got);
    [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr folder, uint count, IntPtr[] items, uint flags);
    public static bool IsClear(IntPtr w) { return IsWindowVisible(w) && ((long)Style(w, -20) & 0x80000) == 0; }
    public static string Text(IntPtr w) { var b = new StringBuilder(4000); GetText(w, 13, (IntPtr)4000, b); return b.ToString(); }
    public static string Short(string path) { var b = new StringBuilder(500); GetShortPathNameW(path, b, 500); return b.ToString(); }
    // Hộp thoại đang hiện của một tiến trình.
    public static IntPtr Box(int owner) {
        for (IntPtr w = IntPtr.Zero; (w = FindWindowEx(IntPtr.Zero, w, "#32770", null)) != IntPtr.Zero;) {
            uint pid; GetWindowThreadProcessId(w, out pid);
            if (pid == owner && IsWindowVisible(w)) return w;
        }
        return IntPtr.Zero;
    }
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr VirtualAllocEx(IntPtr p, IntPtr at, IntPtr size, uint type, uint protect);
    [DllImport("kernel32.dll")] static extern bool VirtualFreeEx(IntPtr p, IntPtr at, IntPtr size, uint type);
    [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr p, IntPtr at, byte[] to, IntPtr size, out IntPtr read);
    // Chữ ở phần thứ hai của dòng trạng thái; Windows ghi chữ vào bộ nhớ của app đó.
    public static string Message(IntPtr bar) {
        uint pid; GetWindowThreadProcessId(bar, out pid); IntPtr p = OpenProcess(0x38, false, pid); if (p == IntPtr.Zero) return "";
        IntPtr at = VirtualAllocEx(p, IntPtr.Zero, (IntPtr)8192, 0x3000, 4); var data = new byte[8192]; IntPtr read;
        Send(bar, 0x40D, (IntPtr)1, at); ReadProcessMemory(p, at, data, (IntPtr)8192, out read);
        VirtualFreeEx(p, at, IntPtr.Zero, 0x8000); CloseHandle(p);
        return Encoding.Unicode.GetString(data).Split('\0')[0];
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Info { public int size; public uint mask; public IntPtr owner; public string verb, file, args, folder; public int show; public IntPtr app, ids; public string cls; public IntPtr key; public uint hot; public IntPtr icon, process; }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool ShellExecuteExW(ref Info info);
    // Windows trả lời gì khi mở file này, hỏi từ ngoài QCfile.
    public static string Ask(string file) {
        string answer = "chưa trả lời sau 15 giây"; var clock = System.Diagnostics.Stopwatch.StartNew();
        var t = new System.Threading.Thread(() => {
            var info = new Info { file = file, mask = 0x100, show = 1 }; info.size = Marshal.SizeOf(typeof(Info));
            bool ok = ShellExecuteExW(ref info); int code = Marshal.GetLastWin32Error(); answer = ok + ", mã " + code + ", " + clock.ElapsedMilliseconds + " ms";
        });
        t.IsBackground = true; t.SetApartmentState(System.Threading.ApartmentState.STA); t.Start(); t.Join(15000); return answer;
    }
    // Mọi cửa sổ có tên đang hiện, để biết Windows hỏi gì.
    public static string Everything() {
        var all = new StringBuilder();
        for (IntPtr w = IntPtr.Zero; (w = FindWindowEx(IntPtr.Zero, w, null, null)) != IntPtr.Zero;) {
            if (!IsWindowVisible(w)) continue; string t = Text(w); if (t == "") continue; uint pid; GetWindowThreadProcessId(w, out pid);
            string name = "?"; try { name = System.Diagnostics.Process.GetProcessById((int)pid).ProcessName; } catch { }
            all.Append("[" + name + ": " + t + "] ");
        }
        return all.ToString();
    }
    public static int Reveal(string file) {
        int code = 0;
        var t = new System.Threading.Thread(() => {
            CoInitializeEx(IntPtr.Zero, 2); IntPtr id; uint got; SHParseDisplayName(file, IntPtr.Zero, out id, 0, out got);
            code = SHOpenFolderAndSelectItems(id, 0, null, 0);
        });
        t.SetApartmentState(System.Threading.ApartmentState.STA); t.Start();
        return t.Join(30000) ? code : -1;
    }
}
"@
$none = [IntPtr]::Zero
$root = Join-Path $env:RUNNER_TEMP "khong explorer"
$app = Join-Path $root "QC file"; $one = Join-Path $root "Thư mục Một"; $two = Join-Path $root "hai, có dấu phẩy"
New-Item $app, $one, $two -ItemType Directory -Force | Out-Null
$exe1 = Join-Path $app "qcfile.exe"
Copy-Item $Exe $exe1; Copy-Item "cai-dat\*.cmd" $app
foreach ($size in 1..5) {
    [IO.File]::WriteAllBytes((Join-Path $one "Ảnh số $size.bin"), (New-Object byte[] ($size * 1024)))
    [IO.File]::WriteAllBytes((Join-Path $two "b, $size.bin"), (New-Object byte[] ($size * 10240)))
}
$hidden = Join-Path $two "an.bin"; [IO.File]::WriteAllBytes($hidden, (New-Object byte[] 10)); (Get-Item $hidden).Attributes = "Hidden"
$zip = Join-Path $root "nén.zip"; Compress-Archive (Join-Path $one "*") $zip -Force
$atRoot = "C:\QC thử gốc, ổ.bin"; [IO.File]::WriteAllBytes($atRoot, (New-Object byte[] 7168))

function Main { [Kx]::FindWindow("QCfileWindow", [NullString]::Value) }
function Child([string]$Class) { [Kx]::FindWindowEx((Main), $none, $Class, [NullString]::Value) }
function Status { [Kx]::Text((Child "msctls_statusbar32")) }
function Title { [Kx]::Text((Main)) }
function Names([IntPtr]$Window) {
    if ($Window -eq $none) { return "" }
    try { ([Windows.Automation.AutomationElement]::FromHandle($Window).FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }) -join " | " } catch { "" }
}
function Message { [Kx]::Message((Child "msctls_statusbar32")) }
function Tabs { [int][Kx]::Send((Child "SysTabControl32"), 0x1304, $none, $none) }
function Watcher { @(Get-Process qcfile -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like "*--canh*" }) }
function Apps { @(Get-Process qcfile -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -notlike "*--canh*" }) }
function Box { foreach ($one in Apps) { $box = [Kx]::Box($one.Id); if ($box -ne $none) { return $box } }; $none }
function Explorers { @(Get-Process explorer -ErrorAction SilentlyContinue).Count }
function See { "tiêu đề '$(Title)', trạng thái '$(Status)', lời báo '$(Message)', $(Tabs) tab, $(@(Apps).Count) app, $(Explorers) explorer.exe, hộp '$((Names (Box)) -replace "\s+", " ")'" }
function Stop-App {
    if ((Main) -ne $none) { [Kx]::PostMessageW((Main), 0x10, $none, $none) | Out-Null }
    $end = (Get-Date).AddSeconds(8); while (@(Apps).Count -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 50 }
}
$failed = @()
function Check([string]$What, [scriptblock]$Do, [scriptblock]$Test, [int]$Seconds = 10) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try { & $Do } catch { "   lỗi khi gọi: $_" | Out-Host }
    while (-not (& $Test)) {
        if ($clock.Elapsed.TotalSeconds -gt $Seconds) { "LỖI | $script:where, ${What}: $(See)" | Out-Host; $script:failed += "$script:where, $What"; return }
        Start-Sleep -Milliseconds 40
    }
    "ĐẠT | $script:where, $What ($($clock.ElapsedMilliseconds) ms): $(See)" | Out-Host
}
function Choose([string]$Path) { Start-Process $exe1 "--chon `"$Path`"" }
function Enter-Key { [Kx]::SetForegroundWindow((Main)) | Out-Null; Start-Sleep -Milliseconds 200; [Kx]::keybd_event(13, 0, 0, $none); [Kx]::keybd_event(13, 0, 2, $none) }
# Chọn sẵn rồi bấm Enter.
function Open-File([string]$Path) { Choose $Path; $end = (Get-Date).AddSeconds(8); while ((Status) -notlike "*đang chọn 1*" -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 50 }; Start-Sleep -Milliseconds 300; Enter-Key }
function Close-Box { foreach ($n in 1..4) { $box = Box; if ($box -eq $none) { return }; [Kx]::PostMessageW($box, 0x10, $none, $none) | Out-Null; Start-Sleep -Milliseconds 400 } }

function Test-Choose {
    $front = { [Kx]::GetForegroundWindow() -eq (Main) -and @(Apps).Count -eq 1 }
    Stop-App
    Check "chọn khi QCfile chưa mở" { Choose (Join-Path $one "Ảnh số 3.bin") } { (Title) -like "Thư mục Một*" -and (Status) -like "5 mục, đang chọn 1 (3*" -and (& $front) }
    Check "tên có dấu phẩy, dùng lại tiến trình" { Choose (Join-Path $two "b, 4.bin") } { (Title) -like "hai, có dấu phẩy*" -and (Status) -like "5 mục, đang chọn 1 (40*" -and (& $front) }
    $tabs = Tabs
    Check "file khác cùng thư mục, dùng lại tab" { Choose (Join-Path $two "b, 2.bin") } { (Status) -like "5 mục, đang chọn 1 (20*" -and (Tabs) -eq $tabs -and (& $front) }
    Check "chữ hoa thường khác nhau" { Choose (Join-Path $one "Ảnh số 1.bin").ToUpper() } { (Title) -like "Thư mục Một*" -and (Status) -like "5 mục, đang chọn 1 (1*" -and (Tabs) -eq $tabs }
    $short = [Kx]::Short($atRoot)
    Check "tên ngắn $short" { Choose $short } { (Title) -like "C:*" -and (Status) -like "*đang chọn 1 (7*" }
    Check "file ở gốc ổ đĩa" { Choose $atRoot } { (Title) -like "C:*" -and (Status) -like "*đang chọn 1 (7*" }
    Check "chính thư mục" { Choose "$one\" } { (Title) -like "khong explorer*" -and (Status) -like "*đang chọn 1" }
    Check "chính ổ đĩa" { Choose "C:\" } { (Title) -like "C:*" }
    $share = "\\localhost\$($two[0])$" + (Join-Path $two "b, 3.bin").Substring(2)
    Check "đường mạng" { Choose $share } { (Title) -like "hai, có dấu phẩy*" -and (Status) -like "5 mục, đang chọn 1 (30*" -and (& $front) } 20
    Check "file không còn" { Choose (Join-Path $one "mất, rồi.bin") } { (Title) -like "Thư mục Một*" -and (Message) -like "*Không thấy*mất, rồi.bin*" -and (Status) -eq "5 mục" }
    Check "cả thư mục không còn" { Choose (Join-Path $two "x\y\z.bin") } { (Title) -like "hai, có dấu phẩy*" -and (Message) -like "*Không thấy*z.bin*" -and (Status) -eq "5 mục" }
    Check "ổ đĩa không còn" { Choose "Q:\x\y.bin" } { (Title) -like "This PC*" -and (Message) -like "*Không thấy Q:\x\y.bin*" }
    Check "file ẩn" { Choose $hidden } { (Title) -like "hai, có dấu phẩy*" -and (Message) -like "*an.bin đang bị ẩn*" }
    Stop-App
    Check "file không còn khi QCfile chưa mở" { Choose (Join-Path $one "mất.bin") } { (Title) -like "Thư mục Một*" -and (Message) -like "*Không thấy*mất.bin*" }
}

# Một bộ mở file giả luôn trả "đã hủy" mà không hiện gì, như SmartScreen lúc không hiện được hộp.
$code = @"
using System; using System.Runtime.InteropServices;
[ComImport, Guid("7F9185B0-CB92-43c5-80A9-92277A4F7B54"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IExec {
    [PreserveSig] int SetKeyState(uint k); [PreserveSig] int SetParameters(IntPtr p); [PreserveSig] int SetPosition(long p);
    [PreserveSig] int SetShowWindow(int s); [PreserveSig] int SetNoShowUI(int s); [PreserveSig] int SetDirectory(IntPtr d); [PreserveSig] int Execute();
}
[ComVisible(true), Guid("6D2B5079-2F0B-48DD-AB7F-97CEC514D30B"), ClassInterface(ClassInterfaceType.None)]
public class Cancel : IExec {
    public int SetKeyState(uint k) { return 0; } public int SetParameters(IntPtr p) { return 0; } public int SetPosition(long p) { return 0; }
    public int SetShowWindow(int s) { return 0; } public int SetNoShowUI(int s) { return 0; } public int SetDirectory(IntPtr d) { return 0; }
    public int Execute() { return unchecked((int)0x800704C7); }
}
"@
$source = Join-Path $root "huy.cs"; $library = Join-Path $root "huy.dll"
Set-Content $source $code -Encoding utf8
& "$env:windir\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:library "/out:$library" $source | Out-Host
$id = "{6D2B5079-2F0B-48DD-AB7F-97CEC514D30B}"
$server = "HKCU\Software\Classes\CLSID\$id\InprocServer32"
reg add $server /ve /d mscoree.dll /f | Out-Null
foreach ($pair in @("Assembly", "huy, Version=0.0.0.0, Culture=neutral, PublicKeyToken=null"), @("Class", "Cancel"), @("RuntimeVersion", "v4.0.30319"), @("ThreadingModel", "Both"), @("CodeBase", ([Uri]$library).AbsoluteUri)) { reg add $server /v $pair[0] /d $pair[1] /f | Out-Null }
reg add "HKCU\Software\Classes\.qcthu" /ve /d qcthu /f | Out-Null
reg add "HKCU\Software\Classes\qcthu\shell\open\command" /ve /d "$env:windir\notepad.exe %1" /f | Out-Null
"ĐO | bộ mở giả nạp được: $(powershell -NoProfile -Command "try { [Activator]::CreateInstance([Type]::GetTypeFromCLSID('$id')) } catch { `$_.Exception.Message }")" | Out-Host
reg add "HKCU\Software\Classes\qcthu\shell\open\command" /v DelegateExecute /d $id /f | Out-Null
# Loại file này không bị hỏi khi có dấu tải từ mạng, để chỉ còn lỗi "đã hủy".
$low = "HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\Associations"
reg add $low /v LowRiskFileTypes /d ".qcthu" /f | Out-Null
# App thật, chưa có chữ ký: chạy được thì để lại một file.
$ran = Join-Path $root "da-chay.txt"; $tool = Join-Path $root "thu.exe"
Set-Content (Join-Path $root "thu.cs") "public static class P { public static void Main() { System.IO.File.WriteAllText(@""$ran"", """"); } }" -Encoding utf8
& "$env:windir\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/out:$tool" (Join-Path $root "thu.cs") | Out-Host
$clean = Join-Path $one "sạch.qcthu"; $marked = Join-Path $two "tải về.qcthu"; $program = Join-Path $two "tải về.exe"

try {
    $script:where = "có Explorer"
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep -Seconds 5 }
    Test-Choose
    "x" | Set-Content $clean; "x" | Set-Content $marked; Copy-Item $tool $program
    foreach ($file in $marked, $program) { Set-Content $file -Stream Zone.Identifier "[ZoneTransfer]`r`nZoneId=3" }
    Check "Windows báo hủy thì im như trước" { Open-File $marked; Start-Sleep -Seconds 2 } { (Box) -eq $none -and (Message) -notlike "*hủy*" } 4
    & (Join-Path $app "Thay Explorer.cmd") /im
    Start-Sleep -Seconds 1
    $watcher = Watcher
    Stop-App

    . (Join-Path $PSScriptRoot "tat-explorer.ps1")
    $script:where = "không Explorer"
    $cpu = { $watcher[0].Refresh(); $watcher[0].TotalProcessorTime.TotalMilliseconds }
    $before = & $cpu; Start-Sleep -Seconds 5
    Check "phần canh còn chạy và nghỉ: $((& $cpu) - $before) ms CPU trong 5 giây" { } { -not $watcher[0].HasExited -and ((& $cpu) - $before) -lt 50 -and (Explorers) -eq 0 } 1
    Remove-Item $clean, $marked, $program
    Test-Choose
    "x" | Set-Content $clean; "x" | Set-Content $marked; Copy-Item $tool $program
    foreach ($file in $marked, $program) { Set-Content $file -Stream Zone.Identifier "[ZoneTransfer]`r`nZoneId=3" }
    Check "chưa lần nào gọi explorer.exe" { } { (Explorers) -eq 0 } 1

    Check "mở ZIP thì nói rõ" { Open-File $zip } { (Names (Box)) -like "*Chưa xem được bên trong file ZIP*" -and (Explorers) -eq 0 }
    Check "bấm Giải nén" { [Kx]::PostMessageW((Box), 0x466, [IntPtr]100, $none) | Out-Null } { @(Get-ChildItem (Join-Path $root "nén") -File -ErrorAction SilentlyContinue).Count -eq 5 -and (Test-Path $zip) }
    Check "file tải từ mạng bị hủy âm thầm thì nói rõ" { Open-File $marked } { (Names (Box)) -like "*có thể SmartScreen*" }
    Check "dấu tải từ mạng vẫn còn" { Close-Box } { (Get-Content $marked -Stream Zone.Identifier) -contains "ZoneId=3" } 1
    Check "file thường bị hủy thì báo ở dòng dưới" { Open-File $clean } { (Message) -like "*sạch.qcthu đã bị hủy*" -and (Box) -eq $none }
    Check "Thuộc tính mở được" { Choose $marked; Start-Sleep -Seconds 1; [Kx]::SetForegroundWindow((Main)) | Out-Null; [Kx]::keybd_event(18, 0, 0, $none); [Kx]::keybd_event(13, 0, 0, $none); [Kx]::keybd_event(13, 0, 2, $none); [Kx]::keybd_event(18, 0, 2, $none) } { (Box) -ne $none }
    Close-Box
    # File exe thật có dấu tải từ mạng: máy ảo hiện gì thì ghi lại, rồi bấm hủy.
    $policy = "HKLM\SOFTWARE\Policies\Microsoft\Windows\System"
    foreach ($level in "mặc định", "Warn", "Block") {
        if ($level -ne "mặc định") { reg add $policy /v EnableSmartScreen /t REG_DWORD /d 1 /f | Out-Null; reg add $policy /v ShellSmartScreenLevel /d $level /f | Out-Null }
        Close-Box; Open-File $program; Start-Sleep -Seconds 5
        "ĐO | exe tải từ mạng, SmartScreen $($level): đã chạy $(Test-Path $ran), $(See), cửa sổ: $([Kx]::Everything())" | Out-Host
        Get-CimInstance Win32_Process -Filter "Name='smartscreen.exe' or Name='consent.exe'" | ForEach-Object { "   đang chạy: $($_.CommandLine)" | Out-Host }
        $seen = (Box) -ne $none -and (Names (Box)) -notlike "*có thể SmartScreen*"
        Close-Box; Start-Sleep -Milliseconds 600
        if ($seen) { Check "SmartScreen $($level): đã thấy hộp của Windows rồi bấm hủy thì không báo thêm" { } { (Box) -eq $none } 1 }
        Close-Box; Remove-Item $ran -ErrorAction SilentlyContinue
        "ĐO | hỏi từ ngoài QCfile: $([Kx]::Ask($program)), đã chạy $(Test-Path $ran), cửa sổ: $([Kx]::Everything())" | Out-Host
        Remove-Item $ran -ErrorAction SilentlyContinue
    }
    Stop-App
    Check "mở thư mục qua registry" { Start-Process $two } { (Title) -like "hai, có dấu phẩy*" -and (Explorers) -eq 0 }
    Check "mở This PC qua registry" { Start-Process "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}" } { (Title) -like "This PC*" }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Check "nút Hiện trong thư mục của app khác" { $script:result = [Kx]::Reveal((Join-Path $one "Ảnh số 2.bin")); $script:took = $clock.ElapsedMilliseconds } { $script:result -eq 0 -and $script:took -lt 5000 -and (Title) -like "Thư mục Một*" -and (Status) -like "*đang chọn 1 (2*" -and (Explorers) -eq 0 }
    Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1

    # Ai đó gọi explorer.exe lúc nó không làm giao diện: phần canh để yên.
    Start-Process explorer.exe "`"$one`""; Start-Sleep -Seconds 5
    $folderWindow = [Kx]::FindWindow("CabinetWClass", [NullString]::Value)
    "ĐO | explorer.exe <thư mục>: cửa sổ $folderWindow, giao diện $([Sh]::GetShellWindow())" | Out-Host
    if ($folderWindow -ne $none -and [Sh]::GetShellWindow() -eq $none) { Check "phần canh để yên cửa sổ Explorer" { } { [Kx]::IsClear($folderWindow) } 1 }
    Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1

    $script:where = "Explorer trở lại"
    Set-ItemProperty $winlogon AutoRestartShell 1 -Type DWord
    Start-Process explorer.exe
    $end = (Get-Date).AddSeconds(20); while ([Sh]::GetShellWindow() -eq $none -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 200 }
    Start-Sleep -Seconds 4
    Check "phần canh làm tiếp, vẫn tiến trình cũ" { Start-Process explorer.exe "/select,`"$(Join-Path $two 'b, 5.bin')`"" } { (Title) -like "hai, có dấu phẩy*" -and (Status) -like "*đang chọn 1 (50*" -and @(Watcher).Count -eq 1 -and (Watcher)[0].Id -eq $watcher[0].Id } 20
} finally {
    & (Join-Path $app "Tra ve Explorer.cmd") /im
    Get-Process qcfile -ErrorAction SilentlyContinue | Stop-Process -Force
}
if ($failed) { throw "Lỗi: $($failed -join '; ')" }
