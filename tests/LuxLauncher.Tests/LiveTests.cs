using System.IO;
using LuxLauncher.Core;
using static LuxLauncher.Tests.Program;

namespace LuxLauncher.Tests;

/// <summary>Needs internet and a few GB: installs real editions of each loader and a mod with its requirements.</summary>
internal static class LiveTests
{
    /// <summary>Opens each installed profile as the demo until its log shows the game drew its menu.</summary>
    internal static async Task PlayAsync(string[] profiles)
    {
        foreach (string profile in profiles)
        {
            var (minecraft, loader) = ProfileName.Describe(profile);
            var item = new Installation { Id = "demo-" + profile, Name = profile, Profile = profile, Minecraft = minecraft, Loader = loader };
            var settings = new LauncherSettings { ScreenWidth = 854, ScreenHeight = 480, MaximumRamMb = 2048, JvmArguments = "-Dlux.test=1" };
            var run = await new GameService().StartAsync(item, CmlLib.Core.Auth.MSession.CreateOfflineSession("LuxTest"), settings, new Progress<JobProgress>(), CancellationToken.None, demo: true);
            bool opened = false;
            for (int i = 0; i < 110 && !opened && !run.Process.HasExited; i++)
            {
                await Task.Delay(500);
                run.Process.Refresh();
                opened = run.Process.MainWindowHandle != 0 && (run.Tail.Contains("Sound engine started") || run.Tail.Contains("OpenAL initialized") || run.Tail.Contains("Created: "));
            }
            Check(opened, $"{profile} opens" + (opened ? "" : "\n" + run.Tail));
            if (!run.Process.HasExited) run.Process.Kill(true);
            var (_, played) = await run.Finished;
            Check(played > TimeSpan.Zero && new FileInfo(run.LogPath).Length > 0, $"{profile} leaves a log and its play time");
        }
    }

    /// <summary>Jogar in the real window: it minimises, the game opens, and closing the game brings it back.</summary>
    internal static async Task FlowAsync()
    {
        using var launcher = new Launcher { Demo = true };
        launcher.Settings.WhilePlaying = WhilePlaying.Minimize;
        var item = launcher.Installations.Add("Teste", "1.20.1", "1.20.1", Loader.Vanilla);
        launcher.Select(item);
        var window = new MainWindow(launcher);
        window.Show();
        await Task.Delay(1500);
        string notice = "";
        launcher.Noticed += x => notice = x.Text;
        var page = (System.Windows.FrameworkElement)((System.Windows.Controls.ContentControl)window.FindName("Page")).Content;
        var play = (System.Windows.Controls.Button)page.FindName("PlayButton");
        play.RaiseEvent(new System.Windows.RoutedEventArgs(System.Windows.Controls.Primitives.ButtonBase.ClickEvent));
        for (int i = 0; i < 90 && launcher.Running == null; i++) await Task.Delay(500);
        Check(launcher.Running == item && window.WindowState == System.Windows.WindowState.Minimized && !play.IsEnabled, "Jogar opens the game and minimises the launcher");
        await Task.Delay(9000);
        window.Close();
        Check(!window.IsVisible && launcher.Running == item, "closing the launcher keeps the game open");
        window.BringBack();
        int id = System.Diagnostics.Process.GetProcessesByName("javaw").Concat(System.Diagnostics.Process.GetProcessesByName("java"))
            .Where(x => { try { return x.MainModule!.FileName.StartsWith(AppPaths.Root, StringComparison.OrdinalIgnoreCase); } catch (Exception) { return false; } }).Select(x => x.Id).First();
        System.Diagnostics.Process.GetProcessById(id).Kill();
        for (int i = 0; i < 20 && launcher.Running != null; i++) await Task.Delay(250);
        Check(launcher.Running == null && window.IsVisible && window.WindowState == System.Windows.WindowState.Normal && play.IsEnabled, "the launcher returns when the game ends");
        Check(item.SecondsPlayed >= 8 && item.LastPlayed != null && notice.Contains("fechou com o erro"), $"play time is saved and the crash is explained: {item.SecondsPlayed} s");
        window.Close();
    }

    internal static async Task RunAsync(string[] args)
    {
        var game = new GameService();
        var loaders = new LoaderService();
        string shown = "";
        var progress = new Progress<JobProgress>(x => { if (x.Text != shown && !x.Text.StartsWith("Baixando Minecraft")) Console.WriteLine("     " + (shown = x.Text)); });
        using var limit = new CancellationTokenSource(TimeSpan.FromMinutes(9));

        var all = (await new VersionCatalog().GetAsync()).Versions;
        Check(all.Count > 900 && all.Any(x => x.Id == "rd-132211"), $"Mojang lists {all.Count} versions");
        Check((await loaders.GetAvailableAsync("1.20.1")).IsSupersetOf([Loader.Fabric, Loader.Forge, Loader.Quilt]) && (await loaders.GetAvailableAsync("rd-132211")).Count == 0, "available loaders");

        var wanted = args.SkipWhile(x => x != "--install").Skip(1).ToArray();
        foreach (string pair in wanted.Length > 0 ? wanted : ["Fabric:1.20.1", "Forge:1.20.1", "Forge:1.8.9", "Quilt:1.20.1", "NeoForge:1.21.1"])
        {
            var parts = pair.Split(':');
            var loader = Enum.Parse<Loader>(parts[0]);
            try
            {
                string profile = loader switch
                {
                    Loader.Vanilla => parts[1],
                    Loader.OptiFine => await OptifineService.InstallAsync((await OptifineService.GetCatalogAsync(limit.Token)).First(x => x.Minecraft == parts[1] && !x.Preview), null, game, progress, limit.Token),
                    _ => await loaders.InstallAsync(loader, parts[1], null, game, progress, limit.Token)
                };
                await game.InstallAsync(profile, progress, limit.Token);
                Check(File.Exists(Path.Combine(AppPaths.Versions, profile, profile + ".json")) && File.Exists(await game.GetJavaAsync(profile, limit.Token)), $"{pair} installs as {profile}");
            }
            catch (Exception ex) { Check(false, $"{pair}: {ex.Message}"); }
        }

        var modrinth = new ModrinthSource();
        var found = await modrinth.SearchAsync("iris", CatalogKind.Mod, "1.20.1", Loader.Fabric, CatalogSort.Relevance, 0, limit.Token);
        var iris = found.First(x => x.Name.StartsWith("Iris"));
        var target = new Installation { Id = "live-mods-" + Guid.NewGuid().ToString("N")[..8], Name = "Live", Minecraft = "1.20.1", Loader = Loader.Fabric };
        int added = await modrinth.InstallAsync(iris, target, progress, limit.Token);
        Check(added >= 2 && target.ModCount == added, $"Iris brings what it needs: {added} mods");
        Check((await VersionCatalog.GetNotesAsync(4)).Count == 4, "patch notes");
    }
}
