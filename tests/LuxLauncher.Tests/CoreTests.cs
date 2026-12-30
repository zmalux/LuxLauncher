using System.IO;
using System.IO.Compression;
using System.IO.Pipes;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using CmlLib.Core.Auth.Microsoft.Sessions;
using LuxLauncher.Core;
using XboxAuthNet.Game;
using XboxAuthNet.Game.Authenticators;
using XboxAuthNet.Game.OAuth;
using static LuxLauncher.Tests.Program;

namespace LuxLauncher.Tests;

internal static class CoreTests
{
    internal static void Run(string scratch)
    {
        Check(Http.Client.DefaultRequestHeaders.UserAgent.ToString().StartsWith("LuxLauncher/"), "the launcher introduces itself to servers");
        Settings();
        Installations();
        Accounts(scratch);
        Loaders();
        Archives(scratch);
        Skins();
        Rust();
        Discord();
        Check(GameRun.Redact("--accessToken SECRET --version 1").Contains("SECRET") == false, "log hides --accessToken");
        Check(!GameRun.Redact("--accessToken, SECRET, --uuid").Contains("SECRET"), "log hides a token printed as a list");
        Check(!GameRun.Redact("(Session ID is token:SECRET:abc)").Contains("SECRET"), "log hides the session of old versions");
        Check(!GameRun.Redact("x eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJzIn0.c2ln y").Contains("eyJ"), "log hides any JWT");
        Check(GameRun.Redact("[12:00:00] Loading 25 mods") == "[12:00:00] Loading 25 mods", "log keeps ordinary lines");
    }

    internal static async Task RunAsync(string scratch)
    {
        await SignIn();
        await DiscordTalks();
        string log = Path.Combine(scratch, "log.txt");
        var seen = new List<string>();
        using (var reader = Reader("--accessToken SECRET\nhello\n")) await GameRun.CopyLogAsync(reader, log, seen.Add);
        Check(File.ReadAllText(log).Contains("hello") && !File.ReadAllText(log).Contains("SECRET") && seen.Count == 2, "game output goes to the log");
        seen.Clear();
        using (var reader = Reader("one\ntwo\n")) await GameRun.CopyLogAsync(reader, Path.Combine(scratch, "missing", "log.txt"), seen.Add);
        Check(seen.Count == 2, "game output is drained even without a log file");

        string old = Path.Combine(AppPaths.LegacyRoot, "Instances", "1.20.1", "saves", "Casa");
        Directory.CreateDirectory(old);
        File.WriteAllText(Path.Combine(old, "level.dat"), "world");
        string version = Path.Combine(AppPaths.LegacyRoot, "Minecraft", "versions", "1.20.1");
        Directory.CreateDirectory(version);
        File.WriteAllText(Path.Combine(version, "1.20.1.json"), "{}");
        var store = new InstallationStore();
        int adopted = await LegacyImport.RunAsync(store, new Progress<JobProgress>(), CancellationToken.None);
        var item = store.Items.FirstOrDefault(x => x.Id == "1.20.1");
        Check(adopted == 1 && item?.WorldCount == 1 && File.Exists(Path.Combine(old, "level.dat")), "KoshLauncher worlds are copied and the originals stay");
        Check(await LegacyImport.RunAsync(store, new Progress<JobProgress>(), CancellationToken.None) == 0, "importing twice adds nothing");
        Directory.Delete(AppPaths.LegacyRoot, true);

        var mine = store.Add("Backup", "1.20.1", "1.20.1", Loader.Fabric);
        string jar = Path.Combine(scratch, "mod.jar");
        File.WriteAllText(jar, "mod");
        Check(InstallationFiles.Add(mine, [jar, jar, log]) == 1 && mine.ModCount == 1, "adds mods from the PC once");
        InstallationFiles.Switch(InstallationFiles.Content(mine)[0]);
        Check(mine.ModCount == 0 && InstallationFiles.Content(mine) is [{ Enabled: false, Title: "mod" }], "a mod can be turned off");
        InstallationFiles.Switch(InstallationFiles.Content(mine)[0]);
        Check(mine.ModCount == 1, "and on again");
        string world = Path.Combine(mine.Directory, "saves", "Casa");
        Directory.CreateDirectory(world);
        File.WriteAllText(Path.Combine(world, "level.dat"), "world"); File.WriteAllText(Path.Combine(world, "session.lock"), "x");
        string backup = Path.Combine(scratch, "backup.zip");
        await InstallationFiles.BackupWorldsAsync(mine, null, backup, new Progress<JobProgress>(), CancellationToken.None);
        using (var zip = ZipFile.OpenRead(backup)) Check(zip.Entries.Select(x => x.FullName).SequenceEqual(["Casa/level.dat"]), "worlds are backed up as ZIP");
        foreach (var each in store.Items.ToArray()) { Directory.Delete(each.Directory, true); store.Remove(each); }

        bool refused = false;
        try { await Http.DownloadAsync("http://example.com/file", Path.Combine(scratch, "file"), CancellationToken.None); } catch (InvalidDataException) { refused = true; }
        Check(refused, "downloads without HTTPS are refused");
    }

    /// <summary>A whole sign-in, with Microsoft's window replaced by a step that hands over what the real one would.</summary>
    private static async Task SignIn()
    {
        var settings = new LauncherSettings();
        var service = new AccountService(settings);
        var signedIn = await service.SignInAsync(steps => steps.AddAuthenticatorWithoutValidator(new SampleSignIn()), CancellationToken.None);
        Check(signedIn is { Name: "LuaMc", Slim: true, SkinUrl: "https://textures.minecraft.net/a" } && settings.AccountId == signedIn.Id, "a Microsoft sign-in is kept");
        Check(!Encoding.UTF8.GetString(File.ReadAllBytes(AppPaths.Accounts)).Contains("sentinel"), "the saved account is encrypted");
        var later = new AccountService(settings);
        Check(later.Current?.Name == "LuaMc" && (await later.RenewAsync(CancellationToken.None))?.AccessToken == "sentinel-token", "the account still plays after the launcher is closed");
        await later.SignOutAsync(signedIn.Id);
        Check(new AccountService(settings).Accounts.Count == 0 && settings.AccountId == null, "signing out forgets it");
        File.Delete(AppPaths.Accounts);
        File.Delete(AppPaths.Settings);
    }

    private sealed class SampleSignIn : IAuthenticator
    {
        public ValueTask ExecuteAsync(AuthenticateContext context)
        {
            MicrosoftOAuthSessionSource.Default.Set(context.SessionStorage, new XboxAuthNet.OAuth.MicrosoftOAuthResponse { AccessToken = "sentinel-ms", RawRefreshToken = "M.R3_BAY.sentinel-refresh", ExpireIn = 3600, ExpiresOn = DateTimeOffset.UtcNow.AddHours(1) });
            JETokenSource.Default.Set(context.SessionStorage, new JEToken { AccessToken = "sentinel-token", Username = "x", ExpiresIn = 86400, ExpiresOn = DateTime.UtcNow.AddDays(1) });
            JEProfileSource.Default.Set(context.SessionStorage, JsonSerializer.Deserialize<JEProfile>(
                """{"id":"0123456789abcdef0123456789abcdef","name":"LuaMc","skins":[{"id":"1","state":"ACTIVE","url":"http://textures.minecraft.net/a","variant":"SLIM"}]}"""));
            return ValueTask.CompletedTask;
        }
    }

    /// <summary>Answers like Discord would and reads what the launcher tells it.</summary>
    private static async Task DiscordTalks()
    {
        using var limit = new CancellationTokenSource(TimeSpan.FromSeconds(20));
        await using var pipe = new NamedPipeServerStream("discord-ipc-7", PipeDirection.InOut, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
        using var discord = new DiscordService(new LauncherSettings()) { Pipe = 7 };
        discord.Refresh();
        discord.ShowPlaying(new Installation { Id = "a", Name = "Aventura", Minecraft = "1.20.1", Loader = Loader.Fabric });
        await pipe.WaitForConnectionAsync(limit.Token);
        var hello = await ReadAsync();
        Check((string?)hello["client_id"] == "356875570916753438", "Discord is told the game is Minecraft");
        byte[] ready = Encoding.UTF8.GetBytes("""{"cmd":"DISPATCH","evt":"READY","data":{"v":1,"config":{"cdn_host":"cdn.discordapp.com","api_endpoint":"//discord.com/api","environment":"production"},"user":{"id":"1","username":"lux","discriminator":"0","avatar":null}},"nonce":null}""");
        await pipe.WriteAsync((byte[])[.. BitConverter.GetBytes(1), .. BitConverter.GetBytes(ready.Length), .. ready], limit.Token);
        JsonNode said;
        do said = await ReadAsync(); while ((string?)said["cmd"] != "SET_ACTIVITY");
        var activity = said["args"]!["activity"]!;
        Check((string?)activity["details"] == "Minecraft 1.20.1" && (string?)activity["state"] == "Fabric" && activity["timestamps"]?["start"] != null, "the profile shows version, loader and time");
        Check(discord.User == "lux", "Ajustes shows who is connected");

        async Task<JsonNode> ReadAsync()
        {
            byte[] head = new byte[8];
            await pipe.ReadExactlyAsync(head, limit.Token);
            byte[] body = new byte[BitConverter.ToInt32(head, 4)];
            await pipe.ReadExactlyAsync(body, limit.Token);
            return JsonNode.Parse(body)!;
        }
    }

    private static StreamReader Reader(string text) => new(new MemoryStream(Encoding.UTF8.GetBytes(text)));

    private static void Settings()
    {
        var settings = LauncherSettings.Load();
        Check(settings.MaximumRamMb >= 2048 && settings.MaximumRamMb <= SystemMemory.TotalMb, "memory default fits this PC");
        settings.Nickname = "Lua_27"; settings.FullScreen = true; settings.WhilePlaying = WhilePlaying.Hide;
        settings.Save();
        var again = LauncherSettings.Load();
        Check(again.Nickname == "Lua_27" && again.FullScreen && again.WhilePlaying == WhilePlaying.Hide, "settings round trip");
        File.WriteAllText(AppPaths.Settings, "{ broken");
        Check(LauncherSettings.Load().Nickname == "LuxPlayer" && File.Exists(AppPaths.Settings + ".bak"), "broken settings are backed up, not fatal");
        File.WriteAllText(AppPaths.Settings, "{\"MaximumRamMb\": 9999999, \"ScreenWidth\": 1}");
        again = LauncherSettings.Load();
        Check(again.MaximumRamMb <= SystemMemory.TotalMb && again.ScreenWidth == 640, "impossible settings are limited");
        File.Delete(AppPaths.Settings);
    }

    private static void Installations()
    {
        var store = new InstallationStore();
        store.FollowLatest("26.4.1");
        store.FollowLatest("26.5");
        Check(store.Items is [{ FollowsLatest: true, Minecraft: "26.5" }], "a new player gets the newest version, which stays newest");
        var a = store.Add("Meu mundo: ação!", "1.20.1", "1.20.1", Loader.Vanilla);
        var b = store.Add("Meu mundo: ação!", "1.20.1", "1.20.1", Loader.Vanilla);
        Check(a.Id != b.Id && Path.GetFullPath(a.Directory).StartsWith(AppPaths.Instances) && Directory.Exists(b.Directory), "same name gets another folder");
        var dots = store.Add("..", "1.20.1", "1.20.1", Loader.Vanilla);
        Check(Path.GetDirectoryName(Path.GetFullPath(dots.Directory)) == AppPaths.Instances, "a name can't leave the folder");
        Check(new InstallationStore().Items.Count == store.Items.Count, "installations round trip");
        foreach (var item in store.Items.Where(x => !x.FollowsLatest).ToArray()) { Directory.Delete(item.Directory); store.Remove(item); }

        Check(ProfileName.Describe("fabric-loader-0.16.0-1.20.1") == ("1.20.1", Loader.Fabric), "reads a Fabric profile");
        Check(ProfileName.Describe("1.20.1-forge-47.4.0") == ("1.20.1", Loader.Forge), "reads a Forge profile");
        Check(ProfileName.Describe("quilt-loader-0.29.1-26.2") == ("26.2", Loader.Quilt), "reads a Quilt profile");
        Check(ProfileName.Describe("1.20.1-OptiFine_HD_U_I6") == ("1.20.1", Loader.OptiFine), "reads an OptiFine profile");
        Check(ProfileName.Edition("fabric-loader-0.16.0-1.20.1", "1.20.1") == "0.16.0" && ProfileName.Edition("quilt-loader-0.30.0-beta.1-1.20.1", "1.20.1") == "0.30.0-beta.1"
            && ProfileName.Edition("1.20.1-forge-47.4.32", "1.20.1") == "47.4.32" && ProfileName.Edition("1.8.9-forge1.8.9-11.15.1.2318-1.8.9", "1.8.9") == "11.15.1.2318"
            && ProfileName.Edition("neoforge-21.1.269", "1.21.1") == "21.1.269", "reads the loader's version for modpacks");
        var own = new Installation { MaximumRamMb = 3072, JvmArguments = "-Dlux=1" };
        var options = GameService.Options(own, CmlLib.Core.Auth.MSession.CreateOfflineSession("Lua"), new LauncherSettings { MaximumRamMb = 2048 });
        Check(!options.IsDemo && !GameService.Options(new Installation(), CmlLib.Core.Auth.MSession.CreateOfflineSession("Lua"), new LauncherSettings()).IsDemo, "Jogar opens the complete game, never the demo");
        Check(options.MaximumRamMb == 3072 && options.ExtraJvmArguments.Any(x => x.Values.Contains("-Dlux=1")), "an installation can have its own memory and Java arguments");
        Check(ProfileName.Describe("26.4.1") == ("26.4.1", Loader.Vanilla), "reads a version named by year");
    }

    private static void Accounts(string scratch)
    {
        string path = Path.Combine(scratch, "accounts.protected");
        var storage = new ProtectedAccountStorage(path);
        storage.Write(JsonNode.Parse("{\"token\":\"sentinel\"}")!, null);
        Check(!Encoding.UTF8.GetString(File.ReadAllBytes(path)).Contains("sentinel"), "account file is encrypted");
        Check((string?)storage.ReadAsJsonNode()!["token"] == "sentinel", "account file round trip");
        File.WriteAllBytes(path, [1, 2, 3]);
        Check(storage.ReadAsJsonNode() == null, "an account file from another PC asks for a new sign-in");
        Check(AccountService.IsValidNickname("Lua_27") && !AccountService.IsValidNickname("ab") && !AccountService.IsValidNickname("tem espaço"), "nickname rules");
        var service = new AccountService(new LauncherSettings { Nickname = "Lua" });
        Check(service.Accounts.Count == 0 && service.Current == null && service.PlayerName == "Lua", "without accounts the nickname plays");

    }

    private static void Loaders()
    {
        Check(LoaderService.Newest(["1.20.1-47.4.5", "1.20.1-47.4.32", "1.20.1-47.4.4", "1.20.2-48.1.0"], LoaderService.Prefix(Loader.Forge, "1.20.1")) == "1.20.1-47.4.32", "newest Forge by number, not by order");
        Check(LoaderService.Newest(["26.4.1.7-beta", "26.4.1.2", "26.4.0.9"], LoaderService.Prefix(Loader.NeoForge, "26.4.1")) == "26.4.1.2", "a stable NeoForge wins over a beta");
        Check(LoaderService.Prefix(Loader.NeoForge, "1.21") == "21.0." && LoaderService.Prefix(Loader.NeoForge, "1.21.1") == "21.1." && LoaderService.Prefix(Loader.NeoForge, "26.4") == "26.4.0.", "NeoForge numbering");
        Check(LoaderService.Newest(["0.20.0-beta.9", "0.19.4", "0.29.2", "0.30.0-beta.1"], "") == "0.29.2", "newest stable Quilt");
        Check(LoaderService.Newest(["1.20.1-47.4.5"], "1.20-") == null, "1.20 does not match 1.20.1");
        var releases = OptifineService.ParseCatalog("x OptiFine_1.20.1_HD_U_I6.jar y preview_OptiFine_1.21_HD_U_J1_pre9.jar OptiFine_1.20.1_HD_U_I6.jar");
        Check(releases.Length == 2 && releases[0].Profile == "1.20.1-OptiFine_HD_U_I6" && releases[1].Preview, "OptiFine catalog");
        Check(Throws<InvalidDataException>(() => OptifineService.ParseFileName("../OptiFine_1.20.1_HD_U_I6.jar")), "OptiFine file names are strict");
        var manifest = VersionCatalog.Parse("{\"latest\":{\"release\":\"26.4.1\",\"snapshot\":\"27w01a\"},\"versions\":[{\"id\":\"27w01a\",\"type\":\"snapshot\",\"releaseTime\":\"2026-12-20T10:00:00+00:00\"}]}");
        Check(manifest.LatestRelease == "26.4.1" && manifest.Versions[0].TypeText == "Snapshot", "Mojang's version list");
    }

    private static void Archives(string scratch)
    {
        Check(Throws<InvalidDataException>(() => AppPaths.ResolveInside(scratch, "../out.txt")) && Throws<InvalidDataException>(() => AppPaths.ResolveInside(scratch, "C:/out.txt")), "paths that leave the folder are refused");
        string zip = Path.Combine(scratch, "Ilha.zip");
        using (var file = ZipFile.Open(zip, ZipArchiveMode.Create)) { file.CreateEntry("level.dat"); file.CreateEntry("region/r.0.0.mca"); }
        CatalogSource.ExtractWorld(zip, Path.Combine(scratch, "saves"));
        Check(File.Exists(Path.Combine(scratch, "saves", "Ilha", "level.dat")), "a world without its own folder gets one");

        string index = "{\"name\":\"Pack\",\"dependencies\":{\"minecraft\":\"1.20.1\",\"fabric-loader\":\"0.16.0\"},\"files\":[" +
            "{\"path\":\"mods/a.jar\",\"downloads\":[\"https://cdn.modrinth.com/a.jar\"],\"hashes\":{\"sha1\":\"1\",\"sha512\":\"2\"}}," +
            "{\"path\":\"mods/b.jar\",\"env\":{\"client\":\"unsupported\"},\"downloads\":[\"https://cdn.modrinth.com/b.jar\"],\"hashes\":{\"sha1\":\"1\",\"sha512\":\"2\"}}]}";
        var pack = ModpackService.ReadModrinth(index);
        Check(pack is { Minecraft: "1.20.1", Loader: Loader.Fabric, LoaderEdition: "0.16.0", Files.Count: 1 }, "reads a Modrinth pack and skips server files");
        Check(Throws<InvalidDataException>(() => ModpackService.ReadModrinth(index.Replace("https://cdn.modrinth.com/a.jar", "https://evil.example/a.jar"))), "packs can't download from any site");
    }

    private static void Skins()
    {
        foreach (int height in new[] { 64, 32 })
        {
            var skin = SkinService.Validate(Png(64, height));
            Check(skin.PixelHeight == height && SkinService.DrawFront(skin, false) is { Width: 16, Height: 32 }, $"skin 64 x {height}");
        }
        Check(Throws<InvalidDataException>(() => SkinService.Validate(Png(32, 32))) && Throws<InvalidDataException>(() => SkinService.Validate(new byte[64])), "other pictures are refused as skin");
    }

    internal static byte[] Png(int width, int height, byte[]? pixels = null)
    {
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(BitmapSource.Create(width, height, 96, 96, PixelFormats.Bgra32, null, pixels ?? new byte[width * height * 4], width * 4)));
        using var stream = new MemoryStream();
        encoder.Save(stream);
        return stream.ToArray();
    }

    private static void Rust()
    {
        Check(RustService.Owns("{\"items\":[{\"name\":\"product_minecraft\"}]}") && !RustService.Owns("{\"items\":[]}") && !RustService.Owns("oops"), "the Rust versions are for accounts that own the game");
        Check(RustService.Versions.Count == 37 && RustService.Supports("1.16.5") && RustService.Supports("1.21.11") && RustService.Supports("26.4.1") && !RustService.Supports("1.16.4") && !RustService.Supports("1.8.9"), "every release from 1.16.5 to 26.4.1 is offered in Rust");
        Check(RustService.Sha256.Length == 64 && RustService.Sha256.All(char.IsAsciiHexDigitLower) && int.TryParse(RustService.Build, out _), "the Rust game to install is a published one");
        Check(RustService.Variables("1.16.5")["HORIZON_SERVER_PROTOCOL"] == "754" && RustService.Variables("1.20.1") is var chosen && chosen["HORIZON_SERVER_PROTOCOL"] == "763" && chosen["LUX_VERSION"] == "1.20.1" && RustService.Variables("26.4.1").Values.All(x => x == null), "each version says how it talks to servers, and the newest asks them");
        Check(RustService.KnownVersion("{\"minecraft\":{\"manifest_sha1\":\"2e78\"}}") == "2e78" && Throws<InvalidDataException>(() => RustService.KnownVersion("{}")), "the Rust game is prepared with the version file it knows");
        string Library(string name, string rules) => "{\"downloads\":{\"artifact\":{\"path\":\"" + name + "\",\"url\":\"https://a/" + name + "\",\"sha1\":\"0\"}}" + rules + "}";
        var wanted = RustService.Libraries("{\"libraries\":[" + string.Join(',', Library("all", ""), Library("windows", ",\"rules\":[{\"action\":\"allow\",\"os\":{\"name\":\"windows\"}}]"),
            Library("linux", ",\"rules\":[{\"action\":\"allow\",\"os\":{\"name\":\"linux\"}}]"), Library("not-mac", ",\"rules\":[{\"action\":\"allow\"},{\"action\":\"disallow\",\"os\":{\"name\":\"osx\"}}]")) + "]}");
        Check(wanted.Select(x => x.Path).SequenceEqual(["all", "windows", "not-mac"]), "the Rust game is prepared with every library its version file asks for on Windows");
        var item = new Installation { Id = "a", Minecraft = "1.16.5", Loader = Loader.Rust };
        Check(RustService.Main.IsFixed && !item.IsFixed && item.Subtitle.Contains("instala na primeira vez") && item.Subtitle.Contains("1.16.5") && item.Subtitle.Contains("Horizon"), "a Rust version credits Horizon and says when it installs");
        var session = new CmlLib.Core.Auth.MSession("Lua", "sentinel-token", "0123") { Xuid = "9" };
        var arguments = RustService.Arguments(item, session, new LauncherSettings());
        Check(arguments.Contains("--session-stdin") && !arguments.Any(x => x.Contains("sentinel") || x.Contains("developer")) && (string?)JsonNode.Parse(RustService.Session(session))!["access_token"] == "sentinel-token", "the account never goes on the game's command line");
    }

    private static void Discord()
    {
        var item = new Installation { Id = "a", Name = "Aventura", Minecraft = "1.20.1", Loader = Loader.Fabric };
        var since = new DateTime(2026, 12, 27, 12, 0, 0, DateTimeKind.Utc);
        var presence = DiscordService.Playing(item, since);
        Check(presence.Details == "Minecraft 1.20.1" && presence.State == "Fabric" && presence.Timestamps.Start == since, "Discord shows version, loader and play time");
        using var off = new DiscordService(new LauncherSettings { DiscordPresence = false });
        off.Refresh(); off.ShowPlaying(item); off.ShowNothing();
        Check(off.User == null, "Discord stays quiet when turned off");
    }
}
