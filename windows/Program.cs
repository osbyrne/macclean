using System.Diagnostics;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace MacClean;

public static class Program
{
    private static readonly HashSet<string> CliCommands = new(StringComparer.Ordinal)
    {
        "help", "-h", "--help",
        "-V", "--version",
        "scan", "clean", "autoclean", "check", "--worker"
    };

    [STAThread]
    public static int Main(string[] args)
    {
        if (args.Length > 0 && CliCommands.Contains(args[0]))
        {
            return RunCoreCli(args);
        }

        WinRT.ComWrappersSupport.InitializeComWrappers();
        Application.Start(_p =>
        {
            var context = new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread());
            SynchronizationContext.SetSynchronizationContext(context);
            _ = new App();
        });
        return 0;
    }

    private static int RunCoreCli(string[] args)
    {
        var corePath = CoreClient.LocateCoreExecutable();
        if (corePath is null)
        {
            Console.Error.WriteLine("[MacClean] Missing macclean-core.exe helper binary.");
            return 1;
        }

        var psi = new ProcessStartInfo
        {
            FileName = corePath,
            UseShellExecute = false
        };
        foreach (var arg in args)
        {
            psi.ArgumentList.Add(arg);
        }

        using var proc = Process.Start(psi);
        if (proc is null)
        {
            return 1;
        }
        proc.WaitForExit();
        return proc.ExitCode;
    }
}
