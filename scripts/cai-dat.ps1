# Cài, cập nhật, gỡ bằng chính qcfile.exe, khi đang và không thay File Explorer.
# Ghi vào Program Files và registry: chỉ chạy trên CI.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qcfile.exe", [Parameter(Mandatory)][string]$Old)
$ErrorActionPreference = "Stop"
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Remove-Item Env:QCFILE_DU_LIEU -ErrorAction SilentlyContinue
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Cd {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SetProp(IntPtr w, string name, IntPtr value);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr RemoveProp(IntPtr w, string name);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
}
"@
$place = Join-Path $env:ProgramFiles "QCfile"; $installed = Join-Path $place "qcfile.exe"
$link = Join-Path ([Environment]::GetFolderPath("Programs")) "QCfile.lnk"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\QCfile"
$down = Join-Path $env:RUNNER_TEMP "Tải về"; New-Item $down -ItemType Directory -Force | Out-Null
$new = Join-Path $down "qcfile (1).exe"; Copy-Item $Exe $new
# Như file tải bằng trình duyệt.
Set-Content $new -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
# Bản khác nội dung, vẫn chạy được: thêm vài byte ở cuối file.
$other = Join-Path $down "qcfile khac.exe"; [IO.File]::WriteAllBytes($other, [IO.File]::ReadAllBytes((Resolve-Path $Exe)) + [byte[]](1..16))
$folder = Join-Path $down "Thư mục thử"; New-Item $folder -ItemType Directory -Force | Out-Null

$failed = @()
function Check([string]$What, [bool]$Ok, $Seen = "") { if ($Ok) { "ĐẠT | $What" | Out-Host } else { "LỖI | ${What}: $Seen" | Out-Host; $script:failed += $What } }
function Until([scriptblock]$Test, [int]$Seconds = 15) { $end = (Get-Date).AddSeconds($Seconds); while (-not (& $Test)) { if ((Get-Date) -gt $end) { return $false }; Start-Sleep -Milliseconds 100 }; $true }
# Không dùng -Wait: nó chờ cả phần canh do lệnh cài mở ra.
# UseShellExecute = $false: file có dấu tải từ mạng mà mở qua vỏ Windows thì hiện hộp hỏi, không ai bấm.
function Run([string]$File, [string[]]$Arguments) { $info = [Diagnostics.ProcessStartInfo]::new($File, ($Arguments -join " ")); $info.UseShellExecute = $false; $p = [Diagnostics.Process]::Start($info); if (-not $p.WaitForExit(60000)) { throw "$Arguments quá 1 phút" }; $p.ExitCode }
function Main { [Cd]::FindWindow("QCfileWindow", [NullString]::Value) }
function Procs([string]$Like) { @(Get-Process qcfile* -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like $Like }) }
function Watchers { Procs "*--canh*" }
function Hash([string]$File) { (Get-FileHash $File).Hash }
function Command([string]$Class, [string]$Verb = "open") { (Get-ItemProperty "HKCU:\Software\Classes\$Class\shell\$Verb\command" -ErrorAction SilentlyContinue)."(default)" }
function Run-Value { (Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -ErrorAction SilentlyContinue).QCfile }
function Replaced {
    (Command "Directory") -eq "`"$installed`" --mo `"%1`"" -and (Command "Drive") -eq "`"$installed`" --mo `"%1`"" -and
    (Command "CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}") -like "`"$installed`" --mo *" -and (Command "CLSID\{645FF040-5081-101B-9F08-00AA002F954E}") -like "`"$installed`" --mo *" -and
    (Command "CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}" "opennewwindow") -eq "`"$installed`"" -and (Run-Value) -eq "`"$installed`" --canh"
}
function Clear-All { -not (Command "Directory") -and -not (Command "Drive") -and -not (Command "CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}" "opennewwindow") -and -not (Run-Value) }
function Only-Exe { ((Get-ChildItem $place -Filter *.moi).Count) -eq 0 }
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep -Seconds 5 }

try {
    # Máy đang dùng bản cũ cài bằng tay, đang thay File Explorer, cửa sổ đang mở.
    New-Item $place -ItemType Directory -Force | Out-Null
    Copy-Item $Old $installed; Copy-Item "cai-dat\*.cmd" $place
    & (Join-Path $place "Thay Explorer.cmd") /im
    Start-Process $folder
    Check "Bản cũ đang mở, có phần canh" (Until { (Main) -ne [IntPtr]::Zero -and (Watchers).Count -eq 1 })
    $code = Run $new @("--cai", "--im")
    Check "Cập nhật bản cũ" ($code -eq 0) $code
    Check "File đã cài đúng là bản mới" ((Hash $installed) -eq (Hash $new))
    Check "Không còn dấu tải từ mạng" (-not (Get-Item $installed -Stream Zone.Identifier -ErrorAction SilentlyContinue))
    Check "Vẫn thay File Explorer" (Replaced)
    Check "Có một phần canh, cửa sổ cũ đã đóng" (Until { (Watchers).Count -eq 1 -and (Watchers)[0].Path -eq $installed -and (Main) -eq [IntPtr]::Zero }) (Procs "*" | ForEach-Object CommandLine)
    $version = (Get-Item $new).VersionInfo.FileVersion
    $props = Get-ItemProperty $entry
    Check "Có trong danh sách app của Windows" ($props.DisplayVersion -eq $version -and $props.UninstallString -eq "`"$installed`" --go") $props
    Check "Có trong menu Start" ((New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -eq $installed)
    Check "Không sót file tạm" (Only-Exe) (Get-ChildItem $place)
    Start-Process $folder
    Check "Bấm vào thư mục mở bằng bản mới" (Until { (Main) -ne [IntPtr]::Zero -and (Procs "*").Where({ $_.MainWindowHandle -eq (Main) -and $_.Path -eq $installed }) }) (Procs "*" | ForEach-Object CommandLine)

    # Đang làm dở thì không đụng gì.
    [Cd]::SetProp((Main), "QCfileDangLam", [IntPtr]1) | Out-Null
    $code = Run $other @("--cai", "--im")
    Check "Đang chép file thì không cập nhật" ($code -eq 1 -and (Hash $installed) -eq (Hash $new) -and (Main) -ne [IntPtr]::Zero) $code
    $code = Run $installed @("--go", "--im")
    Check "Đang chép file thì không gỡ" ($code -eq 1 -and (Replaced) -and (Test-Path $installed)) $code
    [Cd]::RemoveProp((Main), "QCfileDangLam") | Out-Null

    # Mở file mới tải về khi máy có bản cũ hơn: app hỏi, bấm Cập nhật.
    Set-ItemProperty $entry DisplayVersion "1.0.0"
    Start-Process $other
    Check "App hỏi cập nhật" (Until { [Cd]::FindWindow("#32770", "QCfile") -ne [IntPtr]::Zero })
    [Cd]::PostMessageW([Cd]::FindWindow("#32770", "QCfile"), 0x466, [IntPtr]100, [IntPtr]0) | Out-Null
    Check "Cập nhật xong tự mở lại bản đã cài" (Until { (Hash $installed) -eq (Hash $other) -and (Procs "*").Where({ $_.MainWindowHandle -ne 0 -and $_.Path -eq $installed }) -and (Procs "*khac*").Count -eq 0 } 40) (Procs "*" | ForEach-Object CommandLine)
    Check "Vẫn thay File Explorer sau khi cập nhật" ((Replaced) -and (Until { (Watchers).Count -eq 1 }))

    $code = Run $installed @("--go", "--im")
    Check "Gỡ" ($code -eq 0) $code
    Check "Đã trả về File Explorer" (Clear-All)
    Check "Không còn file, menu Start, tiến trình" (-not (Test-Path $place) -and -not (Test-Path $link) -and -not (Test-Path $entry) -and (Until { (Procs "*").Count -eq 0 })) (Get-ChildItem $place -ErrorAction SilentlyContinue)
    Start-Process $folder; Start-Sleep -Seconds 4
    Check "Thư mục mở bằng File Explorer" ((Main) -eq [IntPtr]::Zero)
    (New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.Quit() }

    # Máy chưa có gì.
    $code = Run $new @("--cai", "--im")
    Check "Cài mới, không đụng File Explorer" ($code -eq 0 -and (Test-Path $installed) -and (Clear-All) -and (Procs "*").Count -eq 0) $code
    $code = Run $installed @("--cai", "--thay", "--im")
    Check "Bật thay File Explorer" ($code -eq 0 -and (Replaced) -and (Until { (Watchers).Count -eq 1 })) $code
    $code = Run $installed @("--go", "--im")
    Check "Gỡ lần hai" ($code -eq 0 -and (Clear-All) -and -not (Test-Path $place)) $code
} finally {
    Get-Process qcfile* -ErrorAction SilentlyContinue | Stop-Process -Force
}
if ($failed) { throw "Lỗi: $($failed -join '; ')" }
