using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using CmlLib.Core.Auth;

namespace LuxLauncher.Core;

/// <param name="Folder">Folder of the unpacked game, inside Rust.</param>
/// <param name="Owner">Account that was seen to own the game, so it can still play without internet.</param>
internal sealed record InstalledRust(string Folder, string Sha256, string Owner);

/// <summary>
/// Installs and opens LuxLauncher's Minecraft in Rust, made from Horizon (rust/README.md), through Horizon's Launch API:
/// https://github.com/horizon-rust/horizon/blob/main/docs/api/launch-guide.md
/// One game plays every version: its worlds are always of <see cref="Newest"/>, and the version chosen says how it talks to servers.
/// It is only for an account that owns Java Edition, because the resources come from the player's own Minecraft.
/// </summary>
internal sealed class RustService(GameService game)
{
    internal const string Client = "horizon-client.exe", Newest = "26.4.1";
    private const string Preparer = "horizon-prepare.exe", Asset = "luxlauncher-rust-windows-x64.zip";
    /// <summary>The build this launcher opens, published by .github/workflows/rust-game.yml.</summary>
    internal const string Build = "1", Sha256 = "a50aedf8989183fc920af4c09e5f47937f88f76ad103a04cb7fad2941a499129";
    private const string Url = AppInfo.Repository + "/releases/download/rust-" + Build + "/" + Asset;

    /// <summary>Protocol number of each version's servers.</summary>
    private static readonly Dictionary<string, int> Protocols = new()
    {
        ["26.4.1"] = 779, ["26.4"] = 778, ["26.3"] = 777, ["26.2"] = 776, ["26.1.2"] = 775, ["26.1.1"] = 775, ["26.1"] = 775,
        ["1.21.11"] = 774, ["1.21.10"] = 773, ["1.21.9"] = 773, ["1.21.8"] = 772, ["1.21.7"] = 772, ["1.21.6"] = 771, ["1.21.5"] = 770,
        ["1.21.4"] = 769, ["1.21.3"] = 768, ["1.21.2"] = 768, ["1.21.1"] = 767, ["1.21"] = 767,
        ["1.20.6"] = 766, ["1.20.5"] = 766, ["1.20.4"] = 765, ["1.20.3"] = 765, ["1.20.2"] = 764, ["1.20.1"] = 763, ["1.20"] = 763,
        ["1.19.4"] = 762, ["1.19.3"] = 761, ["1.19.2"] = 760, ["1.19.1"] = 760, ["1.19"] = 759,
        ["1.18.2"] = 758, ["1.18.1"] = 757, ["1.18"] = 757, ["1.17.1"] = 756, ["1.17"] = 755, ["1.16.5"] = 754
    };

    internal static IReadOnlyCollection<string> Versions => Protocols.Keys;
    internal static bool Supports(string minecraft) => Protocols.ContainsKey(minecraft);

    /// <summary>Always in the list. The player adds the other versions in Nova instalação.</summary>
    internal static Installation Main { get; } = new() { Id = "rust-" + Newest, Name = $"Minecraft {Newest} em Rust", Profile = Newest, Minecraft = Newest, Loader = Loader.Rust };

    private static string Folder => Path.Combine(AppPaths.Root, "Rust");
    private static string Resources => Path.Combine(Folder, "resources");
    private static string Record => Path.Combine(Folder, "build.json");
    /// <summary>Where the launcher kept Horizon's own builds until 2.2.0.</summary>
    private static string Old => Path.Combine(AppPaths.Root, "Horizon");

    internal static bool IsInstalled => Program != null;
    /// <summary>False when this launcher brings a newer game than the installed one.</summary>
    internal static bool IsCurrent => IsInstalled && Read()?.Sha256 == Sha256;
    private static string? Program => Read() is { } build && File.Exists(Path.Combine(Folder, build.Folder, Client)) ? Path.Combine(Folder, build.Folder) : null;

    private static InstalledRust? Read()
    {
        try { return JsonSerializer.Deserialize<InstalledRust>(File.ReadAllText(Record)); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException) { return null; }
    }

    /// <summary>Horizon's rule for every launcher: the account that plays must own Minecraft: Java Edition.</summary>
    internal static async Task RequireOwnerAsync(MSession session, CancellationToken token)
    {
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, "https://api.minecraftservices.com/entitlements/mcstore");
            request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", session.AccessToken);
            using var response = await Http.Client.SendAsync(request, token);
            response.EnsureSuccessStatusCode();
            if (!Owns(await response.Content.ReadAsStringAsync(token)))
                throw new InvalidOperationException("Esta conta Microsoft não tem o Minecraft: Java Edition, que as versões em Rust exigem.");
        }
        // Without internet, an account that passed before keeps playing.
        catch (HttpRequestException ex) when (ex.StatusCode == null && Read() is { } known && known.Owner == session.UUID) { }
    }

    internal static bool Owns(string entitlements)
    {
        try { return JsonNode.Parse(entitlements)?["items"]?.AsArray().Any(x => (string?)x?["name"] is "game_minecraft" or "product_minecraft") == true; }
        catch (JsonException) { return false; }
    }

    /// <summary>Downloads the game and prepares it with the player's Minecraft. The previous one stays until the new one is ready.</summary>
    internal async Task InstallAsync(string owner, IProgress<JobProgress> progress, CancellationToken token)
    {
        string staging = AppPaths.NewStaging(), name = Sha256[..12], folder = Path.Combine(Folder, name);
        try
        {
            if (!IsCurrent)
            {
                string zip = Path.Combine(staging, Asset), unpacked = Path.Combine(staging, "build");
                await Http.DownloadAsync(Url, zip, token, progress: x => progress.Report(new("Baixando o Minecraft em Rust", x)), sha256: Sha256);
                progress.Report(new("Abrindo o pacote do jogo..."));
                await Task.Run(() => Unpack(zip, unpacked, token), token);
                AppPaths.DeleteQuietly(folder);
                Directory.CreateDirectory(Folder);
                Directory.Move(unpacked, folder);
            }
            BringOldResources();
            if (await CheckAsync(folder, token) != 0) await PrepareAsync(folder, staging, progress, token);
            AppPaths.DeleteQuietly(Path.Combine(folder, ".local")); // The preparer's copies of files the launcher already has.
            AppPaths.WriteAtomically(Record, JsonSerializer.Serialize(new InstalledRust(name, Sha256, owner)));
            foreach (string old in Directory.GetDirectories(Folder).Where(x => x != folder && x != Resources)) AppPaths.DeleteQuietly(old);
            AppPaths.DeleteQuietly(Old);
        }
        catch when (Read()?.Folder != name) { AppPaths.DeleteQuietly(folder); throw; }
        finally { AppPaths.DeleteQuietly(staging); }
    }

    /// <summary>What Horizon's own 26.4.1 prepared serves this game too, and saves the player some minutes.</summary>
    private static void BringOldResources()
    {
        string old = Path.Combine(Old, Newest, "resources");
        try { if (!Directory.Exists(Resources) && Directory.Exists(old)) Directory.Move(old, Resources); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
    }

    private static void Unpack(string zip, string folder, CancellationToken token)
    {
        using var archive = ZipFile.OpenRead(zip);
        var program = archive.Entries.FirstOrDefault(x => x.Name == Client) ?? throw new InvalidDataException("O pacote não contém o jogo.");
        string prefix = program.FullName[..^program.Name.Length];
        foreach (var entry in archive.Entries.Where(x => x.Name.Length > 0 && x.FullName.StartsWith(prefix, StringComparison.Ordinal)))
        {
            token.ThrowIfCancellationRequested();
            string target = AppPaths.ResolveInside(folder, entry.FullName[prefix.Length..]);
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            entry.ExtractToFile(target, true);
        }
    }

    /// <summary>Whether the installed game has everything it needs to open.</summary>
    internal static async Task<bool> IsReadyAsync(CancellationToken token) => Program is { } folder && await CheckAsync(folder, token) == 0;

    private static Task<int> CheckAsync(string folder, CancellationToken token) => RunAsync(folder, ["--check", "--output", Resources], null, token);

    /// <summary>Turns the player's own Minecraft files into what the Rust game reads. Java is only used here.</summary>
    private async Task PrepareAsync(string folder, string staging, IProgress<JobProgress> progress, CancellationToken token)
    {
        await game.InstallAsync(Newest, progress, token);
        string java = Path.GetDirectoryName(Path.GetDirectoryName(await game.GetJavaAsync(Newest, token)))!;
        var version = JsonNode.Parse(await File.ReadAllTextAsync(Path.Combine(AppPaths.Versions, Newest, Newest + ".json"), token));
        var server = version?["downloads"]?["server"] ?? throw new InvalidDataException("A Mojang não publicou o servidor desta versão, que a preparação usa.");
        string jar = Path.Combine(staging, "server.jar");
        await Http.DownloadAsync((string)server["url"]!, jar, token, (string?)server["sha1"], progress: x => progress.Report(new("Baixando os dados do Minecraft", x)));

        // Mojang republishes this file with other libraries, sounds or languages, and the preparer only takes the one its package names.
        string known = KnownVersion(await File.ReadAllTextAsync(Path.Combine(folder, "research-lock.json"), token)), described = Path.Combine(staging, Newest + ".json");
        await Http.DownloadAsync($"https://piston-meta.mojang.com/v1/packages/{known}/{Newest}.json", described, token, known);
        foreach (var (path, url, sha1) in Libraries(await File.ReadAllTextAsync(described, token)))
        {
            string library = AppPaths.ResolveInside(Path.Combine(AppPaths.Minecraft, "libraries"), path);
            if (!File.Exists(library)) await Http.DownloadAsync(url, library, token, sha1);
        }

        string text = "Preparando o jogo em Rust...";
        progress.Report(new(text));
        string? error = null;
        int code = await RunAsync(folder, ["--prepare", "--server-jar", jar, "--version-json", described, "--minecraft-dir", AppPaths.Minecraft, "--java-home", java, "--output", Resources, "--complete", "--progress", "json"], line =>
        {
            try
            {
                var said = JsonNode.Parse(line);
                if (said?["fraction"] is { } fraction) progress.Report(new(text, (double)fraction * 100));
                error = (string?)said?["error"] ?? error;
            }
            catch (JsonException) { }
        }, token);
        if (code != 0) throw new IOException("A preparação do jogo em Rust falhou. " + error);
    }

    /// <summary>SHA-1 of the version file that the package was made for.</summary>
    internal static string KnownVersion(string researchLock) =>
        (string?)JsonNode.Parse(researchLock)?["minecraft"]?["manifest_sha1"] ?? throw new InvalidDataException("O pacote do jogo em Rust está incompleto.");

    /// <summary>The libraries that a version file asks for on Windows.</summary>
    internal static IReadOnlyList<(string Path, string Url, string Sha1)> Libraries(string version)
    {
        static bool Matches(JsonNode? rule) => rule?["os"] is not { } os || (string?)os["name"] == "windows";
        return [.. (JsonNode.Parse(version)?["libraries"]?.AsArray() ?? [])
            .Where(x => x?["rules"] is not JsonArray rules || (string?)rules.LastOrDefault(Matches)?["action"] == "allow")
            .Select(x => x?["downloads"]?["artifact"]).OfType<JsonObject>()
            .Select(x => ((string)x["path"]!, (string)x["url"]!, (string)x["sha1"]!))];
    }

    /// <summary>Opens the game with the player's account, handed over by standard input so no other program can read it.</summary>
    /// <param name="session">Null only in the tests: opens single-player without an account.</param>
    internal static GameRun Start(Installation item, MSession? session, LauncherSettings settings)
    {
        string folder = Program ?? throw new FileNotFoundException("O jogo em Rust não está instalado.");
        Directory.CreateDirectory(item.Directory);
        var process = new Process { StartInfo = new(Path.Combine(folder, Client)) { WorkingDirectory = item.Directory } };
        foreach (string argument in Arguments(item, session, settings)) process.StartInfo.ArgumentList.Add(argument);
        foreach (var (name, value) in Variables(item.Minecraft))
            if (value == null) process.StartInfo.Environment.Remove(name); else process.StartInfo.Environment[name] = value;
        return GameRun.Start(process, Path.Combine(item.Directory, "launcher-logs"), session == null ? null : Session(session));
    }

    internal static string[] Arguments(Installation item, MSession? session, LauncherSettings settings) =>
    [
        "--resources", Resources, "--game-dir", item.Directory, "--home", item.Directory,
        "--width", settings.ScreenWidth.ToString(), "--height", settings.ScreenHeight.ToString(),
        .. settings.FullScreen ? ["--fullscreen"] : Array.Empty<string>(),
        session == null ? "--developer-single-player" : "--session-stdin"
    ];

    /// <summary>How the game talks to servers. The newest version asks each server which one it is; the others are what the player chose.</summary>
    internal static Dictionary<string, string?> Variables(string minecraft)
    {
        bool chosen = minecraft != Newest && Supports(minecraft);
        return new() { ["HORIZON_SERVER_PROTOCOL"] = chosen ? Protocols[minecraft].ToString() : null, ["LUX_VERSION"] = chosen ? minecraft : null };
    }

    internal static string Session(MSession session)
    {
        var said = new JsonObject { ["name"] = session.Username, ["uuid"] = session.UUID, ["access_token"] = session.AccessToken, ["user_type"] = "msa" };
        if (!string.IsNullOrEmpty(session.Xuid)) said["xuid"] = session.Xuid;
        return said.ToJsonString();
    }

    private static async Task<int> RunAsync(string folder, string[] arguments, Action<string>? line, CancellationToken token)
    {
        var start = new ProcessStartInfo(Path.Combine(folder, Preparer), arguments)
        {
            UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = folder,
            RedirectStandardOutput = true, RedirectStandardError = true, StandardOutputEncoding = Encoding.UTF8
        };
        using var process = Process.Start(start) ?? throw new IOException("A preparação do jogo em Rust não abriu.");
        using var stop = token.Register(() => { try { process.Kill(true); } catch (InvalidOperationException) { } });
        var errors = process.StandardError.ReadToEndAsync(CancellationToken.None);
        while (await process.StandardOutput.ReadLineAsync(CancellationToken.None) is { } text) line?.Invoke(text);
        await errors;
        await process.WaitForExitAsync(CancellationToken.None);
        token.ThrowIfCancellationRequested();
        return process.ExitCode;
    }
}
