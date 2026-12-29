# Đo tốc độ tìm trong thư mục con. Chỉ đọc: không sửa, xóa hay chuyển file nào, chỉ ghi cài đặt tạm của app
# vào thư mục Temp rồi dọn đi. Không in tên file hay đường dẫn.
# Chạy: powershell -ExecutionPolicy Bypass -File do-tim-kiem.ps1 [-New bản-mới.exe]
param(
    [string]$Old = "C:\Program Files\QCfile\qcfile.exe",
    [string]$New = "",
    [string]$Folder = "",
    [int]$Runs = 5
)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -ReferencedAssemblies Accessibility @"
using System; using System.Collections.Generic; using System.IO; using System.Runtime.InteropServices;
public static class Do {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr Send(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] public static extern IntPtr SendText(IntPtr w, uint m, IntPtr a, string text);
    [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr w, uint id, ref Guid kind, [MarshalAs(UnmanagedType.Interface)] out Accessibility.IAccessible found);
    /// Chữ trong các phần của dòng trạng thái.
    public static string Message(IntPtr bar) {
        var kind = new Guid("618736e0-3c3d-11cf-810c-00aa00389b71"); Accessibility.IAccessible found;
        if (AccessibleObjectFromWindow(bar, 0xFFFFFFFC, ref kind, out found) != 0) return "";
        string all = "";
        for (int part = 1; part <= found.accChildCount; part++)
            all += " / " + found.get_accName(part) + " " + found.get_accValue(part);
        return all;
    }
    static readonly List<string> names = new List<string>();
    static readonly List<int> depths = new List<int>();
    public static int Files;
    /// Đọc tên mọi mục, không đi theo liên kết, bỏ qua chỗ Windows không cho đọc.
    /// Trả về thư mục nhỏ nhất bên trong còn có ít nhất `least` file.
    public static string Read(string root, int least) {
        names.Clear(); depths.Clear(); Files = 0;
        var folders = new List<DirectoryInfo>(); var parents = new List<int>(); var levels = new List<int>(); var counts = new List<int>();
        folders.Add(new DirectoryInfo(root)); parents.Add(-1); levels.Add(1); counts.Add(0);
        for (int at = 0; at < folders.Count; at++) {
            try {
                foreach (var item in folders[at].EnumerateFileSystemInfos()) {
                    names.Add(item.Name.ToLowerInvariant()); depths.Add(levels[at]);
                    var folder = item as DirectoryInfo;
                    if (folder == null) { Files++; counts[at]++; }
                    else if ((item.Attributes & FileAttributes.ReparsePoint) == 0) {
                        folders.Add(folder); parents.Add(at); levels.Add(levels[at] + 1); counts.Add(0);
                    }
                }
            } catch (UnauthorizedAccessException) { } catch (IOException) { }
        }
        int best = -1;
        for (int at = folders.Count - 1; at >= 0; at--) {
            if (counts[at] >= least && (best < 0 || counts[at] <= counts[best])) best = at;
            if (at > 0) counts[parents[at]] += counts[at];
        }
        return best < 0 ? null : folders[best].FullName;
    }
    static int Count(string word, out bool isNear) {
        int count = 0; isNear = false;
        for (int i = 0; i < names.Count; i++)
            if (names[i].Contains(word)) { count++; if (depths[i] == 1) isNear = true; }
        return count;
    }
    /// Các chữ có trong 1 tới 150 mục, không mục nào nằm ngay ngoài cùng. Ưu tiên mục nằm sâu.
    public static string[] Words(int wanted) {
        var found = new List<string>();
        for (int least = 4; least >= 2 && found.Count == 0; least--)
            for (int step = 1; step < 3000 && found.Count < wanted; step++) {
                int at = (int)(step * 104729L % names.Count);
                if (depths[at] < least) continue;
                // Một đoạn chữ không dấu trong tên, tối đa 12 chữ.
                foreach (var part in System.Text.RegularExpressions.Regex.Matches(names[at], "[a-z0-9_-]{5,12}")) {
                    string word = part.ToString(); bool isNear;
                    if (found.Contains(word)) continue;
                    int count = Count(word, out isNear);
                    if (count >= 1 && count <= 150 && !isNear) { found.Add(word); break; }
                }
            }
        return found.ToArray();
    }
}
"@

$data = Join-Path $env:TEMP "qcfile-do-$PID"
New-Item $data -ItemType Directory | Out-Null
$env:QCFILE_DU_LIEU = $data
$script:app = $null
function Reset-Settings {
    # Chế độ thử bật mà chưa chọn thư mục: app không sửa được gì.
    [IO.File]::WriteAllText((Join-Path $data "cai-dat.txt"), "che-do-thu=co`r`n")
}
function Child([string]$Class, [IntPtr]$After = [IntPtr]::Zero) { [Do]::FindWindowEx($script:app.MainWindowHandle, $After, $Class, [NullString]::Value) }
function Count { [int][Do]::Send($script:list, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero) }
function Message {
    # Phần thứ hai của dòng trạng thái.
    [Do]::Message($script:bar)
}
function Open([string]$Exe) {
    Reset-Settings
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $script:app = Start-Process $Exe -ArgumentList "`"$Folder`"" -PassThru
    while ($script:app.MainWindowHandle -eq 0) {
        if ($clock.Elapsed.TotalSeconds -gt 20) { throw "Không thấy cửa sổ" }
        Start-Sleep -Milliseconds 5; $script:app.Refresh()
    }
    $script:list = Child "SysListView32"
    while ((Count) -eq 0) {
        if ($clock.Elapsed.TotalSeconds -gt 20) { throw "Danh sách trống" }
        Start-Sleep -Milliseconds 5
    }
    $script:opened = $clock.ElapsedMilliseconds
    $script:bar = Child "msctls_statusbar32"
    $script:filter = Child "Edit" (Child "Edit")
    Start-Sleep -Milliseconds 1200
}
function Close-App {
    $script:app.CloseMainWindow() | Out-Null
    if (-not $script:app.WaitForExit(8000)) { throw "App không thoát" }
}
function Search([string]$Word) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [Do]::SendText($script:filter, 0xC, [IntPtr]::Zero, $Word) | Out-Null
    $first = 0
    while ($true) {
        if (-not $first -and (Count) -gt 0) { $first = $clock.ElapsedMilliseconds }
        $text = Message
        if ($text -like "*Đã tìm xong*") { break }
        if ($clock.Elapsed.TotalSeconds -gt 60) { throw "Tìm quá 1 phút. Dòng trạng thái: $text" }
        Start-Sleep -Milliseconds 5
    }
    $all = $clock.ElapsedMilliseconds
    if (-not $first) { $first = $all }
    @{ First = $first; All = $all; Found = (Count); Fast = $text -like "*(QCsearch)*" }
}
function Middle($Values) { $sorted = @($Values | Sort-Object); $sorted[[int][Math]::Floor($sorted.Count / 2)] }

try {
    if (-not $Folder) {
        # Thư mục nhỏ nhất có từ 50.000 file, để đo không quá lâu.
        foreach ($place in $env:USERPROFILE, $env:ProgramFiles, $env:SystemRoot) {
            $Folder = [Do]::Read($place, 50000)
            if ($Folder) { break }
        }
        if (-not $Folder) { throw "Không có thư mục nào đủ 50.000 file" }
    }
    [Do]::Read($Folder, 0) | Out-Null
    "ĐO | thư mục có {0:N0} file" -f [Do]::Files
    $service = Get-CimInstance Win32_Service -Filter "Name LIKE '%QCsearch%'" | Select-Object -First 1
    $hasPipe = @([IO.Directory]::GetFiles("\\.\pipe\") | Where-Object { $_ -like "*\QCsearch" }).Count -gt 0
    "ĐO | QCsearch: dịch vụ $(if ($service) { $service.State } else { 'không có' }), đường hỏi $(if ($hasPipe) { 'có' } else { 'không có' })"
    $words = [Do]::Words(3)
    if ($words.Count -lt 1) { throw "Không chọn được chữ để tìm" }
    $versions = [ordered]@{ "cũ" = $Old }
    if ($New) { $versions["mới"] = $New }
    $results = @{}
    foreach ($name in @($versions.Keys)) {
        $exe = Get-Item $versions[$name]
        $versions[$name] = $exe.FullName
        "ĐO | bản ${name}: $($exe.VersionInfo.FileVersion), {0:N0} KB" -f ($exe.Length / 1KB)
        $results[$name] = @()
        # Lượt làm nóng, không tính.
        Open $exe.FullName; Search $words[0] | Out-Null; Close-App
    }
    for ($at = 0; $at -lt $words.Count; $at++) {
        foreach ($run in 1..$Runs) {
            foreach ($name in $versions.Keys) {
                Open $versions[$name]
                $script:app.Refresh()
                $memory = $script:app.PrivateMemorySize64 / 1MB
                $one = Search $words[$at]
                Close-App
                $results[$name] += [pscustomobject]@{ Word = $at; First = $one.First; All = $one.All; Found = $one.Found; Fast = $one.Fast; Open = $script:opened; Memory = $memory }
            }
        }
        foreach ($name in $versions.Keys) {
            $rows = $results[$name] | Where-Object Word -eq $at
            "ĐO | chữ $($at + 1), bản ${name}: kết quả đầu $(Middle $rows.First) ms, đủ $(Middle $rows.All) ms (từ $(($rows.All | Measure-Object -Minimum).Minimum) tới $(($rows.All | Measure-Object -Maximum).Maximum)), $(($rows.Found | Sort-Object -Unique) -join '/') mục, qua QCsearch $(@($rows | Where-Object Fast).Count)/$Runs lần"
        }
    }
    foreach ($name in $versions.Keys) {
        "ĐO | bản ${name}: mở tới khi thấy danh sách $(Middle $results[$name].Open) ms, RAM riêng lúc rảnh {0:N1} MB" -f (Middle $results[$name].Memory)
    }
    if ($New -and $service -and $service.ProcessId) {
        $before = (Get-Process -Id $service.ProcessId).PrivateMemorySize64 / 1MB
        Open $versions["mới"]
        foreach ($turn in 1..200) {
            $word = $words[$turn % $words.Count]
            [Do]::SendText($script:filter, 0xC, [IntPtr]::Zero, $word.Substring(0, 5 + $turn % ($word.Length - 4))) | Out-Null
            Start-Sleep -Milliseconds 150
            if ($turn % 50 -eq 0) {
                "ĐO | RAM riêng dịch vụ QCsearch sau $turn lần tìm: {0:N1} MB (trước đó {1:N1})" -f ((Get-Process -Id $service.ProcessId).PrivateMemorySize64 / 1MB), $before
            }
        }
        Close-App
    }
} finally {
    if ($script:app -and -not $script:app.HasExited) { $script:app.Kill() }
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
}
