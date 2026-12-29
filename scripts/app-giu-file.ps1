# Nút "Xem trong QCTaskManager" với bản phát hành thật của app đó, và so tốc độ mở với QCfile 1.8.0.
# Có cài app và đổi tên file: chỉ chạy trên máy ảo GitHub, bằng Windows PowerShell.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qcfile.exe", [string]$Partner = "v1.2.1", [string]$Before = "v1.8.0")
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Gf {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr w, uint m, IntPtr a, StringBuilder b);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string name, string title);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
    public static string Text(IntPtr w) { var b = new StringBuilder(500); SendMessage(w, 0xD, (IntPtr)500, b); return b.ToString(); }
    // Cửa sổ đang hiện của một tiến trình, theo tên lớp.
    public static IntPtr Shown(int owner, string name) {
        for (IntPtr w = IntPtr.Zero; (w = FindWindowEx(IntPtr.Zero, w, name, null)) != IntPtr.Zero;) {
            uint pid; GetWindowThreadProcessId(w, out pid);
            if (pid == owner && IsWindowVisible(w)) return w;
        }
        return IntPtr.Zero;
    }
}
"@
$none = [IntPtr]::Zero
$root = Join-Path $env:RUNNER_TEMP "giu-file"
if (Test-Path $root) { throw "Thư mục thử đã có sẵn: $root" }
$folder = Join-Path $root "thu"
$env:QCFILE_DU_LIEU = Join-Path $root "du-lieu"
New-Item $folder, $env:QCFILE_DU_LIEU -ItemType Directory -Force | Out-Null
"che-do-thu=khong`r`n" | Set-Content (Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt") -NoNewline -Encoding utf8
$failures = New-Object Collections.ArrayList
function Assert($Name, $Pass, $Detail) {
    Write-Host "$(if ($Pass) { 'ĐẠT' } else { 'LỖI' }) | $Name`: $Detail"
    if (-not $Pass) { $null = $failures.Add($Name) }
}
function Wait-For($Seconds, $Test) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        if (& $Test) { return $true }
        Start-Sleep -Milliseconds 30
    }
    $false
}
# File tải về phải khớp mã SHA-256 đi kèm.
function Save-Release($Repo, $Tag, $Name) {
    $to = Join-Path $root "$Repo-$Tag"
    New-Item $to -ItemType Directory | Out-Null
    foreach ($file in $Name, "SHA256SUMS.txt") {
        foreach ($try in 1..3) {
            try { Invoke-WebRequest "https://github.com/Gnouc123/$Repo/releases/download/$Tag/$file" -OutFile (Join-Path $to $file) -UseBasicParsing; break }
            catch { if ($try -eq 3) { throw }; Start-Sleep (5 * $try) }
        }
    }
    $hash = (Get-FileHash (Join-Path $to $Name) -Algorithm SHA256).Hash
    if (-not (Select-String -Path (Join-Path $to "SHA256SUMS.txt") -Pattern "^$hash\s+$([regex]::Escape($Name))" -Quiet)) { throw "$Name tải về không khớp mã" }
    Join-Path $to $Name
}
function Press([byte[]]$Keys) {
    foreach ($key in $Keys) { foreach ($up in 0, 2) { [Gf]::keybd_event($key, 0, $up, $none); Start-Sleep -Milliseconds 20 } }
}
function Send-Text([string]$Text) { Press ([byte[]]$Text.ToUpper().ToCharArray()) }

# App giữ file: có cửa sổ, nên QCTaskManager đóng nhẹ được.
$keeper = Join-Path $root "GiuFile.exe"
Add-Type -OutputAssembly $keeper -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms -TypeDefinition @"
using System; using System.IO; using System.Windows.Forms;
static class Keeper { [STAThread] static void Main(string[] a) { using (new FileStream(a[0], FileMode.Open, FileAccess.Read, FileShare.Read)) Application.Run(new Form { Text = "GiuFile" }); } }
"@
$opened = New-Object Collections.ArrayList
function Open($File, $Arguments) {
    $options = @{ FilePath = $File; PassThru = $true }
    if ($Arguments) { $options.ArgumentList = $Arguments }
    $process = Start-Process @options
    $null = $process.Handle; $null = $opened.Add($process)
    $process
}
function Dialog { [Gf]::Shown($app.Id, "#32770") }
function Read-Dialog {
    $window = Dialog
    if ($window -eq $none) { return "không có hộp" }
    $all = [Windows.Automation.AutomationElement]::FromHandle($window).FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
    ($all | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join " | "
}
function Click($Id) { $null = [Gf]::PostMessage((Dialog), 0x466, [IntPtr]$Id, $none) } # TDM_CLICK_BUTTON
# Bấm phím với file đang bị giữ, tới khi hộp hỏi hiện ra.
function Ask-About($File, $Keys) {
    $script:holder = Open $keeper "`"$File`""
    if (-not (Wait-For 10 { [Gf]::FindWindowEx($none, $none, [NullString]::Value, "GiuFile") -ne $none })) { throw "App giữ file không mở" }
    Start-Sleep -Milliseconds 1300 # Danh sách nhớ các chữ vừa gõ trong một giây.
    $null = [Gf]::SetForegroundWindow($main); Start-Sleep -Milliseconds 200
    Send-Text ([IO.Path]::GetFileNameWithoutExtension($File)); Start-Sleep -Milliseconds 200
    & $Keys
    $null = Wait-For 10 { (Dialog) -ne $none }
    Start-Sleep -Milliseconds 300
    Read-Dialog
}
# Sau khi bấm nút: QCTaskManager chọn đúng app giữ file, rồi đóng app đó bằng chính nút của nó.
function Test-Partner($Name) {
    $null = Wait-For 15 { ($script:tasks = [Gf]::FindWindowEx($none, $none, "QCTaskManagerMain", [NullString]::Value)) -ne $none -and [Gf]::GetDlgItem($tasks, 111) -ne $none }
    $list = [Gf]::GetDlgItem($tasks, 101); $button = [Gf]::GetDlgItem($tasks, 105)
    $chosen = Wait-For 15 { [int][Gf]::SendMessage($list, 0x1032, $none, $none) -eq 1 -and [Gf]::IsWindowEnabled($button) }
    Assert "$Name`: có chọn dòng" $chosen "'$([Gf]::Text([Gf]::GetDlgItem($tasks, 103)))'"
    Assert "$Name`: hộp của QCfile còn mở, app giữ file chưa bị đóng" ((Dialog) -ne $none -and -not $holder.HasExited) (Read-Dialog)
    Write-Host "ĐO | $Name`: QCTaskManager ở trên cùng: $([Gf]::GetForegroundWindow() -eq $tasks)"
    $null = [Gf]::PostMessage($tasks, 0x111, [IntPtr]105, $none)
    $closed = $holder.WaitForExit(8000)
    Assert "$Name`: đúng app đang giữ file, app khác còn nguyên" ($closed -and -not $other.HasExited) "đã đóng: $closed"
}
$button = "Xem trong QCTaskManager"
try {
    $new = (Resolve-Path $Exe).Path
    $first = Join-Path $folder "mot.txt"; $second = Join-Path $folder "hai.txt"
    foreach ($file in $first, $second) { "noi dung" | Set-Content $file }
    $other = Open "charmap"
    $app = Open $new "`"$folder`""
    if (-not (Wait-For 15 { ($script:main = [Gf]::Shown($app.Id, "QCfileWindow")) -ne $none })) { throw "QCfile không hiện cửa sổ" }
    Start-Sleep -Seconds 1

    if ([Gf]::FindWindowEx($none, $none, "QCTaskManagerMain", [NullString]::Value) -ne $none) { throw "QCTaskManager đã mở sẵn" }
    $rename = { Press @(113); Start-Sleep -Milliseconds 300; Send-Text "xong"; Press @(13) }
    $text = Ask-About $first $rename
    Assert "Máy không có QCTaskManager: đổi tên có hộp, không có nút" ($text -like "*Đang mở bởi: GiuFile*" -and $text -like "*Bỏ qua*" -and $text -notlike "*$button*") $text
    Click 101
    $null = Wait-For 5 { (Read-Dialog) -like "*Không đổi tên được*" }
    Assert "Bỏ qua thì giữ tên cũ, báo như trước" ((Read-Dialog) -like "*Không đổi tên được*" -and (Test-Path $first)) (Read-Dialog)
    Click 100
    $null = Wait-For 5 { (Dialog) -eq $none }
    $null = $holder.CloseMainWindow(); $null = $holder.WaitForExit(5000)

    $zip = Save-Release "QCTaskManager" $Partner "QCTaskManager.zip"
    Expand-Archive $zip (Join-Path $root "ban-chay")
    $portable = Join-Path $root "ban-chay\qctaskmanager.exe"
    Write-Host "QCTaskManager $((Get-Item $portable).VersionInfo.FileVersion)"
    $running = Open $portable
    if (-not (Wait-For 15 { [Gf]::Shown($running.Id, "QCTaskManagerMain") -ne $none })) { throw "QCTaskManager không mở" }
    Start-Sleep -Seconds 2
    $text = Ask-About $first $rename
    Assert "QCTaskManager đang mở: hộp có nút" ($text -like "*$button*") $text
    Click 102
    Test-Partner "Đổi tên, QCTaskManager đang mở"
    Click 100
    $renamed = Join-Path $folder "xong.txt"
    Assert "Thử lại thì đổi tên xong" (Wait-For 8 { (Test-Path $renamed) -and -not (Test-Path $first) }) "$((Get-ChildItem $folder).Name)"
    $null = $running.CloseMainWindow(); $null = $running.WaitForExit(8000)

    $install = Start-Process $portable "--thay bat" -PassThru; $null = $install.Handle
    if (-not $install.WaitForExit(60000) -or $install.ExitCode -ne 0) { throw "Không cài được QCTaskManager: $($install.ExitCode)" }
    $text = Ask-About $second { Press @(46) }
    Assert "QCTaskManager đã cài, chưa mở: xóa có hộp kèm nút" ($text -like "*Đang mở bởi: GiuFile*" -and $text -like "*$button*" -and -not (Get-Process QCTaskManager -ErrorAction SilentlyContinue)) $text
    Click 102
    Test-Partner "Xóa, QCTaskManager chưa mở"
    Assert "Mở đúng bản đã cài" ((Get-Process QCTaskManager).Path -eq "$env:ProgramFiles\QCTaskManager\QCTaskManager.exe") "$((Get-Process QCTaskManager).Path)"
    Click 100
    Assert "Thử lại thì xóa xong" (Wait-For 8 { -not (Test-Path $second) }) "$((Get-ChildItem $folder).Name)"
    $null = Wait-For 5 { (Dialog) -eq $none }
    Get-Process QCTaskManager | ForEach-Object { $null = $_.CloseMainWindow() }
    $null = $app.CloseMainWindow(); $null = $app.WaitForExit(8000)

    # So với bản trước, mở xen kẽ, lấy số giữa. 14 lượt thì cùng một exe vẫn lệch nhau tới 9 ms.
    $old = Save-Release "QCfile" $Before "qcfile.exe"
    $all = @{ $old = @(); $new = @() }
    foreach ($run in 0..60) {
        foreach ($file in $(if ($run % 2) { $old, $new } else { $new, $old })) {
            $watch = [Diagnostics.Stopwatch]::StartNew()
            $one = Open $file "`"$folder`""
            while (($window = [Gf]::Shown($one.Id, "QCfileWindow")) -eq $none -or [Gf]::Text([Gf]::FindWindowEx($window, $none, "msctls_statusbar32", [NullString]::Value)) -notlike "* mục*") {
                if ($watch.Elapsed.TotalSeconds -gt 15) { throw "QCfile không mở" }
                Start-Sleep -Milliseconds 1
            }
            $time = $watch.Elapsed.TotalMilliseconds
            $memory = $null
            if ($run -le 10) { Start-Sleep -Milliseconds 700; $one.Refresh(); $memory = $one.PrivateMemorySize64 / 1MB }
            if ($run) { $all[$file] += [pscustomobject]@{ Time = $time; Memory = $memory } }
            $null = $one.CloseMainWindow(); $null = $one.WaitForExit(8000)
        }
    }
    function Middle($File, $What) { $sorted = @($all[$File].$What | Where-Object { $null -ne $_ } | Sort-Object); [math]::Round($sorted[[int][math]::Floor($sorted.Count / 2)], 2) }
    $slower = (Middle $new Time) - (Middle $old Time); $heavier = (Middle $new Memory) - (Middle $old Memory)
    Write-Host "ĐO | mở tới khi có danh sách: $Before $(Middle $old Time) ms, bản này $(Middle $new Time) ms; RAM riêng: $(Middle $old Memory) MB, bản này $(Middle $new Memory) MB; exe $((Get-Item $old).Length / 1KB) KB, bản này $((Get-Item $new).Length / 1KB) KB"
    foreach ($file in $old, $new) { Write-Host "ĐO | từng lượt mở (ms): $(($all[$file].Time | ForEach-Object { [math]::Round($_) }) -join ' ')" }
    Assert "Không chậm và không nặng hơn $Before" ($slower -le 5 -and $heavier -le 0.2) "chậm hơn $slower ms, nặng hơn $heavier MB"
} finally {
    foreach ($process in $opened) { if (-not $process.HasExited) { $process.Kill() } }
    Get-Process QCTaskManager -ErrorAction SilentlyContinue | Stop-Process -Force
}
if ($failures.Count) { throw "Lỗi: $($failures -join '; ')" }
