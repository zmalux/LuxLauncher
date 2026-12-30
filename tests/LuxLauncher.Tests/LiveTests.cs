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

    /// <summary>Downloads the Rust game and prepares it with today's files from Mojang. Needs no graphics card.</summary>
    internal static async Task PrepareAsync()
    {
        string shown = "";
        await System.Windows.Threading.Dispatcher.Yield(System.Windows.Threading.DispatcherPriority.ApplicationIdle); // The application clears the staging folder as it starts.
        var rust = new RustService(new GameService());
        var watch = System.Diagnostics.Stopwatch.StartNew();
        await rust.InstallAsync("test", new Progress<JobProgress>(x => { if (x.Text != shown && !x.Text.StartsWith("Baixando Minecraft")) Console.WriteLine("     " + (shown = x.Text)); }), CancellationToken.None);
        Check(RustService.IsCurrent && await RustService.IsReadyAsync(CancellationToken.None), $"the Rust game is prepared in {watch.Elapsed.TotalSeconds:0} s");
    }

    /// <summary>Installs the Rust game from the launcher and opens two of its versions, in single-player without an account.</summary>
    internal static async Task RustAsync()
    {
        using var launcher = new Launcher { Demo = true };
        string notice = "", shown = "";
        launcher.Noticed += x => notice = x.Text;
        launcher.JobChanged += () => { if (launcher.Job.Text != shown && !launcher.Job.Text.StartsWith("Baixando Minecraft")) Console.WriteLine("     " + (shown = launcher.Job.Text)); };
        var old = launcher.Installations.Items.FirstOrDefault(x => x.IsRust) ?? launcher.Installations.Add("Minecraft 1.16.5 em Rust", "1.16.5", "1.16.5", Loader.Rust);
        foreach (var item in new[] { RustService.Main, old })
        {
            foreach (string round in new[] { "installs and opens", "opens again without preparing" })
            {
                (notice, shown) = ("", "");
                var watch = System.Diagnostics.Stopwatch.StartNew();
                var play = launcher.PlayAsync(item);
                while (launcher.Running == null && !play.IsCompleted) await Task.Delay(200);
                var game = System.Diagnostics.Process.GetProcessesByName("horizon-client").FirstOrDefault(x => x.MainModule!.FileName.StartsWith(AppPaths.Root, StringComparison.OrdinalIgnoreCase));
                Check(launcher.Running == item && game != null && RustService.IsCurrent, $"{item.Name} {round} in {watch.Elapsed.TotalSeconds:0} s {notice}");
                string log = Path.Combine(item.Directory, "launcher-logs");
                for (int i = 0; i < 40 && !Said("first frame"); i++) await Task.Delay(500);
                Check(Said("first frame"), $"{item.Name} shows its first frame");
                game!.Kill();
                await play;
                Check(launcher.Running == null && !item.Subtitle.Contains("instala"), $"{item.Name} returns to the launcher");

                bool Said(string words) => Directory.GetFiles(log).Any(x => { using var reader = new StreamReader(new FileStream(x, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)); return reader.ReadToEnd().Contains(words); });
            }
        }
    }

    /// <summary>Builds a real modpack as a player would: old mod, update, more mods, export, and import again.</summary>
    internal static async Task ModpackAsync()
    {
        using var limit = new CancellationTokenSource(TimeSpan.FromSeconds(90));
        using var launcher = new Launcher();
        var quiet = new Progress<JobProgress>();
        string profile = await launcher.Loaders.InstallAsync(Loader.Fabric, "1.20.1", null, launcher.Game, quiet, limit.Token);
        var item = launcher.Installations.Add("Pacote da Lua", profile, "1.20.1", Loader.Fabric);
        const string Old = "https://cdn.modrinth.com/data/AANobbMI/versions/vgceLbdH/sodium-fabric-mc1.20-0.4.10%2Bbuild.27.jar";
        await Http.DownloadAsync(Old, Path.Combine(item.Directory, "mods", "sodium-old.jar"), limit.Token, "b11e18bb09f06c3f8028fa2c090072976fa326d0");

        var content = InstallationFiles.Content(item);
        await launcher.Content.DescribeAsync(content, limit.Token);
        await launcher.Content.FindUpdatesAsync(content, item, limit.Token);
        Check(content is [{ Title: "Sodium", IconUrl: not null, Update: { IsRelease: true } }], "recognises an old mod and finds its update");
        await ContentService.UpdateAsync(content[0], quiet, limit.Token);
        content = InstallationFiles.Content(item);
        await launcher.Content.DescribeAsync(content, limit.Token);
        await launcher.Content.FindUpdatesAsync(content, item, limit.Token);
        Check(content is [{ Update: null, Title: "Sodium" }] && !File.Exists(Path.Combine(item.Directory, "mods", "sodium-old.jar")), "the update replaces the old file");

        var menu = (await launcher.Modrinth.SearchAsync("mod menu", CatalogKind.Mod, "1.20.1", Loader.Fabric, CatalogSort.Relevance, 0, limit.Token)).First(x => x.Name == "Mod Menu");
        await launcher.Modrinth.InstallAsync(menu, item, quiet, limit.Token);
        var shader = (await launcher.Modrinth.SearchAsync("complementary", CatalogKind.Shader, "1.20.1", null, CatalogSort.Downloads, 0, limit.Token))[0];
        await launcher.Modrinth.InstallAsync(shader, item, quiet, limit.Token);
        var second = await launcher.Modrinth.SearchAsync("", CatalogKind.Mod, "1.20.1", Loader.Fabric, CatalogSort.Downloads, CatalogSource.PageSize, limit.Token);
        Check(second.Count == CatalogSource.PageSize && second.All(x => x.Id != menu.Id || x.Name == "Mod Menu"), "the catalog has a second page");
        void Write(string name, string text) { string path = Path.Combine(item.Directory, name); Directory.CreateDirectory(Path.GetDirectoryName(path)!); File.WriteAllText(path, text); }
        Write("config/menu.json", "{}"); Write("mods/meu.jar", "own"); Write("mods/off.jar.disabled", "off"); Write("options.txt", "fov:1"); Write("logs/latest.log", "private");
        var parts = ModpackExport.Parts(item);
        Check(parts.Where(x => x.Usual).Select(x => x.Name).SequenceEqual(["mods", "config", "shaderpacks"]) && parts.Any(x => x is { Name: "options.txt", Usual: false }) && parts.All(x => x.Name != "logs"), "personal files stay out unless chosen");

        string file = Path.Combine(AppPaths.Root, "pacote.mrpack");
        var result = await ModpackExport.SaveAsync(item, new("Pacote da Lua", "1.0.0", "Teste"), parts.Where(x => x.Usual).Select(x => x.Name), file, launcher.Content, quiet, limit.Token);
        int linked = item.ModCount - 1 + 1;
        Check(result == new PackResult(linked, 2), $"exports links to Modrinth and keeps the rest inside: {result}");
        var again = await launcher.Modpacks.InstallFileAsync(file, null, null, quiet, limit.Token);
        string[] Files(Installation x, string folder) => [.. Directory.GetFiles(Path.Combine(x.Directory, folder)).Select(y => Path.GetFileName(y)).Where(y => !y.EndsWith(".disabled")).Order()];
        Check(again.Name == "Pacote da Lua" && again.Profile == profile && Files(again, "mods").SequenceEqual(Files(item, "mods")) && Files(again, "shaderpacks").SequenceEqual(Files(item, "shaderpacks")) && File.Exists(Path.Combine(again.Directory, "config", "menu.json")) && !File.Exists(Path.Combine(again.Directory, "options.txt")),
            "importing it gives the same modpack");
        await launcher.DuplicateAsync(again);
        Check(launcher.Installations.Items.Any(x => x.Name == "Pacote da Lua (cópia)" && x.ModCount == again.ModCount), "an installation can be duplicated");
        var pack = (await launcher.Modrinth.SearchAsync("simply optimized", CatalogKind.Modpack, "1.20.1", null, CatalogSort.Relevance, 0, limit.Token))[0];
        var ready = await launcher.Modpacks.InstallAsync(launcher.Modrinth, pack, "1.20.1", quiet, limit.Token);
        Check(ready.ModCount > 3 && File.Exists(ready.PicturePath), $"a modpack from Modrinth installs with its picture: {ready.Name}, {ready.ModCount} mods");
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
