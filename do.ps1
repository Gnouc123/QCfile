Add-Type -Language CSharp @"
using System; using System.Text; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices;
public static class H {
 delegate void P(IntPtr h, uint ev, IntPtr w, int o, int c, uint t, uint ms);
 [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint a, uint b, IntPtr m, P p, uint pid, uint tid, uint f);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder s, int n);
 [StructLayout(LayoutKind.Sequential)] struct M { public IntPtr h; public uint m; public IntPtr a, b; public uint t; public int x, y; }
 [DllImport("user32.dll")] static extern bool PeekMessage(out M m, IntPtr w, uint a, uint b, uint r);
 [DllImport("user32.dll")] static extern uint MsgWaitForMultipleObjects(uint n, IntPtr h, bool all, uint ms, uint mask);
 [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint a, bool i, uint p);
 [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
 [DllImport("ntdll.dll")] static extern int NtQueryInformationProcess(IntPtr h, int c, IntPtr b, int n, out int r);
 static string Cmd(uint pid) { IntPtr h = OpenProcess(0x1000, false, pid); if (h == IntPtr.Zero) return "(không mở được)"; IntPtr b = Marshal.AllocHGlobal(66000); int r; int s = NtQueryInformationProcess(h, 60, b, 66000, out r); CloseHandle(h);
  if (s != 0) return "(mã " + s.ToString("x") + ")"; string t = Marshal.PtrToStringUni(Marshal.ReadIntPtr(b, 8), Marshal.ReadInt16(b) / 2); Marshal.FreeHGlobal(b); return t; }
 public static List<string> Run(string arg, int ms) {
  var log = new List<string>(); var seen = new HashSet<string>(); int total = 0; var c = Stopwatch.StartNew(); uint mine = 0;
  P p = (h, ev, w, o, ch, t, tt) => { total++; uint pid; GetWindowThreadProcessId(w, out pid); var s = new StringBuilder(99); GetClassName(w, s, 99);
    if (pid == mine || s.ToString() == "CabinetWClass") { string k = pid + " " + ev.ToString("x") + " obj" + o + " " + s; if (seen.Add(k) && log.Count < 14) log.Add(c.ElapsedMilliseconds + "ms " + k + " " + (pid == mine ? Cmd(pid) : "")); } };
  SetWinEventHook(0x8000, 0x8002, IntPtr.Zero, p, 0, 0, 0);
  M m; while (PeekMessage(out m, IntPtr.Zero, 0, 0, 1)) {} c.Restart();
  mine = (uint)Process.Start("explorer.exe", arg).Id;
  while (c.ElapsedMilliseconds < ms) { MsgWaitForMultipleObjects(0, IntPtr.Zero, false, 20, 0x4ff); while (PeekMessage(out m, IntPtr.Zero, 0, 0, 1)) {} }
  log.Add("tổng tin " + total); GC.KeepAlive(p); return log; }
}
"@
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep 5 }
foreach ($i in 1..4) { $d = "$env:RUNNER_TEMP\n$i"; mkdir $d -Force | Out-Null; 1..5 | % { Set-Content "$d\f$_.txt" x }
 "ĐO --- $i"; [H]::Run("/select,`"$d\f4.txt`"", 2500) | % { "ĐO | $_" } }
