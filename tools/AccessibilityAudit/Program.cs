using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using Axe.Windows.Automation.Data;
using System.Text.Json;
using System.Windows.Automation;
using Axe.Windows.Automation;

// Inspect one existing studio process. This audit never sends input or captures the desktop.
if (args.Length != 1 || !int.TryParse(args[0], out int pid) || pid <= 0)
{
    Console.Error.WriteLine("Pass the process ID of a running VoxForge studio window.");
    return 2;
}

using var process = Process.GetProcessById(pid);
var target = StudioWindow.Find(pid);
var window = AutomationElement.FromHandle(target);
var deadline = Stopwatch.StartNew();
AutomationElementCollection buttons;
do
{
    buttons = window.FindAll(TreeScope.Descendants,
        new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button));
    if (buttons.Cast<AutomationElement>().Any(b => b.Current.Name is "Start live" or "Stop live"))
        break;
    if (deadline.Elapsed >= TimeSpan.FromSeconds(5))
        throw new InvalidOperationException($"Studio transport missing from UIA window {window.Current.Name} ({target}). Buttons: {string.Join(", ", buttons.Cast<AutomationElement>().Select(b => b.Current.Name))}");
    Thread.Sleep(100);
} while (true);

var config = Config.Builder.ForProcessId(pid).WithOutputFileFormat(OutputFileFormat.None).Build();
var scan = await ScannerFactory.CreateScanner(config).ScanAsync(null, CancellationToken.None);
if (scan.WindowScanOutputs.Count == 0)
    throw new InvalidOperationException("Axe.Windows did not discover a window.");

int failures = 0;
foreach (var output in scan.WindowScanOutputs)
{
    failures += output.ErrorCount;
    foreach (var error in output.Errors)
        Console.WriteLine(JsonSerializer.Serialize(error));
}
Console.WriteLine($"Axe.Windows found {failures} errors in {scan.WindowScanOutputs.Count} scan results. UIA exposed {buttons.Count} buttons.");
return failures == 0 ? 0 : 1;

internal static class StudioWindow
{
    private delegate bool Visitor(IntPtr handle, IntPtr parameter);

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(Visitor visitor, IntPtr parameter);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr handle, out int processId);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowText(IntPtr handle, StringBuilder title, int capacity);

    internal static IntPtr Find(int pid)
    {
        IntPtr target = IntPtr.Zero;
        var titles = new List<string>();
        EnumWindows((handle, _) =>
        {
            GetWindowThreadProcessId(handle, out int owner);
            if (owner != pid) return true;
            var title = new StringBuilder(256);
            GetWindowText(handle, title, title.Capacity);
            titles.Add(title.ToString());
            if (!title.ToString().StartsWith("VoxForge", StringComparison.Ordinal)) return true;
            target = handle;
            return false;
        }, IntPtr.Zero);
        if (target == IntPtr.Zero)
            throw new InvalidOperationException($"VoxForge window missing. Discovered titles: {string.Join(", ", titles)}");
        return target;
    }
}
