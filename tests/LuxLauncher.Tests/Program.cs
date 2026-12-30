using System.IO;
using System.Windows;
using System.Windows.Threading;
using LuxLauncher;
using LuxLauncher.Core;

namespace LuxLauncher.Tests;

/// <summary>
/// dotnet run --project tests/LuxLauncher.Tests            quick checks and a picture of every page
/// dotnet run --project tests/LuxLauncher.Tests -- --live --keep  installs real versions of each loader
/// dotnet run --project tests/LuxLauncher.Tests -- --keep --play 1.20.1  opens installed profiles in demo mode and closes them
/// dotnet run --project tests/LuxLauncher.Tests -- --modpack  creates, exports and imports a modpack with real mods
/// dotnet run --project tests/LuxLauncher.Tests -- --keep --prepare  installs and prepares the Rust game without opening it
/// dotnet run --project tests/LuxLauncher.Tests -- --keep --rust  installs the Rust game and opens it as 26.4.1 and 1.16.5, without an account
/// dotnet run --project tests/LuxLauncher.Tests -- --keep --flow  presses Jogar in the real window, as a player would
/// </summary>
internal static class Program
{
    private static int failures;

    internal static void Check(bool ok, string name)
    {
        Console.WriteLine((ok ? "PASS " : "FAIL ") + name);
        if (!ok) failures++;
    }

    internal static bool Throws<T>(Action action) where T : Exception
    {
        try { action(); return false; } catch (T) { return true; }
    }

    [STAThread]
    private static int Main(string[] args)
    {
        string scratch = Path.Combine(Path.GetTempPath(), "LuxLauncher-tests", Guid.NewGuid().ToString("N"));
        // Set before anything reads AppPaths, so the tests never touch the player's data.
        Environment.SetEnvironmentVariable("LUXLAUNCHER_DATA", args.Contains("--keep") ? Path.Combine(Path.GetTempPath(), "LuxLauncher-tests", "kept") : Path.Combine(scratch, "data"));
        Environment.SetEnvironmentVariable("LUXLAUNCHER_LEGACY_DATA", Path.Combine(scratch, "legacy"));
        string pictures = Environment.GetEnvironmentVariable("LUX_PICTURES") ?? Path.Combine(scratch, "pictures");
        Directory.CreateDirectory(pictures);

        var app = new App();
        app.InitializeComponent();
        SynchronizationContext.SetSynchronizationContext(new DispatcherSynchronizationContext());
        Run(async () =>
        {
            if (args.Contains("--play")) { await LiveTests.PlayAsync(args.SkipWhile(x => x != "--play").Skip(1).ToArray()); return; }
            if (args.Contains("--flow")) { await LiveTests.FlowAsync(); return; }
            if (args.Contains("--prepare")) { await LiveTests.PrepareAsync(); return; }
            if (args.Contains("--rust")) { await LiveTests.RustAsync(); return; }
            if (args.Contains("--modpack")) { await LiveTests.ModpackAsync(); return; }
            if (args.Contains("--live")) { await LiveTests.RunAsync(args); return; }
            CoreTests.Run(scratch);
            await CoreTests.RunAsync(scratch);
            await WindowTests.RunAsync(pictures);
        });
        Console.WriteLine("Pictures: " + pictures);
        Console.WriteLine(failures == 0 ? "All checks passed." : failures + " check(s) failed.");
        return failures == 0 ? 0 : 1;
    }

    private static void Run(Func<Task> work)
    {
        var frame = new DispatcherFrame();
        var task = work();
        task.ContinueWith(_ => frame.Continue = false, TaskScheduler.Default);
        Dispatcher.PushFrame(frame);
        task.GetAwaiter().GetResult();
    }
}
