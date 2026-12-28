# Which threads of a program were at work: for a program that should be at rest and is not. Loaded with a dot in front.
Add-Type @"
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices;
public static class Threads {
  [DllImport("kernel32.dll")] static extern IntPtr OpenThread(uint a, bool i, int id);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern int GetThreadDescription(IntPtr h, out IntPtr s);
  [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr p);
  [DllImport("ntdll.dll")] static extern int NtQueryInformationThread(IntPtr h, int what, out long v, int size, IntPtr got);
  public static Dictionary<int, double> Used(int pid) {
    var r = new Dictionary<int, double>();
    foreach (ProcessThread t in Process.GetProcessById(pid).Threads) try { r[t.Id] = t.TotalProcessorTime.TotalMilliseconds; } catch { }
    return r;
  }
  // Its name, or where it began.
  static string Name(int pid, int id) {
    var h = OpenThread(0x40, false, id); if (h == IntPtr.Zero) return "gone";
    try {
      IntPtr s; if (GetThreadDescription(h, out s) >= 0) { var n = Marshal.PtrToStringUni(s); LocalFree(s); if (!string.IsNullOrEmpty(n)) return n; }
      long at; if (NtQueryInformationThread(h, 9, out at, 8, IntPtr.Zero) == 0)
        foreach (ProcessModule m in Process.GetProcessById(pid).Modules) if (at >= (long)m.BaseAddress && at < (long)m.BaseAddress + m.ModuleMemorySize) return m.ModuleName + "+" + (at - (long)m.BaseAddress).ToString("x");
      return "somewhere";
    } finally { CloseHandle(h); }
  }
  public static string[] Since(int pid, Dictionary<int, double> was) {
    var r = new List<string>();
    foreach (var t in Used(pid)) { double w; was.TryGetValue(t.Key, out w); if (t.Value - w > 10) r.Add(string.Format("{0} {1}: {2:0} ms", t.Key, Name(pid, t.Key), t.Value - w)); }
    return r.ToArray();
  }
}
"@
