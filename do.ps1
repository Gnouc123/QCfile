if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep 5 }
$sh = New-Object -ComObject Shell.Application
function Wins { @($sh.Windows() | ? { $_.FullName -like "*explorer.exe" }) }
function Measure1($label, $file, $sec = 6) {
    $c = [Diagnostics.Stopwatch]::StartNew(); $w0 = 0; $exit = 0; $foc = ''; $sel = 0; $selName=''
    $p = Start-Process explorer.exe "/select,`"$file`"" -PassThru
    while ($c.Elapsed.TotalSeconds -lt $sec) {
        if (-not $exit -and $p.HasExited) { $exit = $c.ElapsedMilliseconds }
        $w = Wins | select -First 1
        if ($w) { if (-not $w0) { $w0 = $c.ElapsedMilliseconds; $cl = (Get-CimInstance Win32_Process -Filter "Name='explorer.exe'" | % CommandLine) -join ' || ' }
            try { $f = $w.Document.FocusedItem; if ($f -and -not $foc) { $foc = "$($f.Name)@$($c.ElapsedMilliseconds)" }
            if (-not $sel -and $w.Document.SelectedItems().Count) { $sel = $c.ElapsedMilliseconds; $selName = $w.Document.SelectedItems().Item(0).Name } } catch {} }
        Start-Sleep -Milliseconds 10
    }
    "ĐO | $label | cửa sổ $w0 | tiến trình thoát $exit | focus $foc | chọn $sel $selName | lệnh: $cl"
    Wins | % { $_.Quit() }; Start-Sleep 1
}
$r = Join-Path $env:RUNNER_TEMP "do"
foreach ($i in 1..4) { $d = "$r\m$i"; mkdir $d -Force | Out-Null; 1..5 | % { Set-Content "$d\f$_.txt" x } 
  Measure1 "mới $i lần 1" "$d\f4.txt"; Measure1 "mới $i lần 2" "$d\f3.txt" 4 }
$d = "$r\nhieu"; mkdir $d | Out-Null; 1..3000 | % { [IO.File]::WriteAllText("$d\f$_.txt","") }; Measure1 "3000 lần 1" "$d\f2999.txt" 
Measure1 "3000 lần 2" "$d\f2998.txt"
Measure1 "Windows lần 1" "C:\Windows\notepad.exe"; Measure1 "Program Files" "C:\Program Files\Git\git-bash.exe"
