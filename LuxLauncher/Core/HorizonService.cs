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

/// <summary>One Minecraft version that Horizon has in Rust, and the exact build known to open here.</summary>
/// <param name="Tag">Release of the Horizon project. "nightly" is its newest; the dated ones are deleted after a week.</param>
/// <param name="Kept">Copy of the known build, unchanged, for when Horizon's own release is gone or moved to another version.</param>
internal sealed record HorizonBuild(string Minecraft, string Tag, string Sha256, string Kept)
{
    internal string Id => "rust-" + Minecraft;
    internal string Folder => Path.Combine(AppPaths.Root, "Horizon", Minecraft);
    internal string Resources => Path.Combine(Folder, "resources");
    internal string Record => Path.Combine(Folder, "build.json");
    internal bool IsInstalled => Program != null;
    internal string? Program => Read() is { } build && File.Exists(Path.Combine(Folder, build.Folder, HorizonService.Client)) ? Path.Combine(Folder, build.Folder) : null;

    internal InstalledHorizon? Read()
    {
        try { return JsonSerializer.Deserialize<InstalledHorizon>(File.ReadAllText(Record)); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException) { return null; }
    }
}

/// <param name="Owner">Account that was seen to own the game, so it can still play without internet.</param>
internal sealed record InstalledHorizon(string Folder, string Sha256, string Owner);

/// <summary>
/// Installs and opens Minecraft rewritten in Rust, following Horizon's Launch API for other launchers:
/// https://github.com/horizon-rust/horizon/blob/main/docs/api/launch-guide.md
/// It is only for an account that owns Java Edition, because the resources come from the player's own Minecraft.
/// </summary>
internal sealed class HorizonService(GameService game)
{
    internal const string Client = "horizon-client.exe";
    private const string Preparer = "horizon-prepare.exe", Asset = "horizon-windows-x64.zip";
    private const string Project = "https://github.com/horizon-rust/horizon/releases/download/";
    private const string Release = "https://api.github.com/repos/horizon-rust/horizon/releases/tags/";

    internal static IReadOnlyList<HorizonBuild> Builds { get; } =
    [
        new("26.4.1", "nightly", "37978981c1e18eda36fec1d8e9ea755264ee81e1ffbdb19956c82b904e66ae85", "horizon-26.4.1"),
        new("26.3", "nightly-2026-12-20", "0bc9b6953a1de74ce973a91fd2e025158d3552fa7a0dfa10c295c5a40a8def4b", "horizon-26.3")
    ];

    internal static HorizonBuild Of(Installation item) => Builds.First(x => x.Id == item.Id);

    internal static IReadOnlyList<Installation> Installations { get; } =
        [.. Builds.Select(x => new Installation { Id = x.Id, Name = $"Minecraft {x.Minecraft} em Rust", Minecraft = x.Minecraft, Loader = Loader.Horizon })];

    /// <summary>Horizon's rule for every launcher: the account that plays must own Minecraft: Java Edition.</summary>
    internal static async Task RequireOwnerAsync(HorizonBuild build, MSession session, CancellationToken token)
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
        catch (HttpRequestException ex) when (ex.StatusCode == null && build.Read() is { } known && known.Owner == session.UUID) { }
    }

    internal static bool Owns(string entitlements)
    {
        try { return JsonNode.Parse(entitlements)?["items"]?.AsArray().Any(x => (string?)x?["name"] is "game_minecraft" or "product_minecraft") == true; }
        catch (JsonException) { return false; }
    }

    /// <summary>Downloads the build and prepares it with the player's Minecraft. The previous one stays until the new one is ready.</summary>
    /// <returns>False when the newest build is already here.</returns>
    internal async Task<bool> InstallAsync(HorizonBuild build, string owner, IProgress<JobProgress> progress, CancellationToken token)
    {
        progress.Report(new("Procurando o Horizon..."));
        var sources = new List<(string Url, string Sha256)>();
        if (await NewestAsync(build, token) is { } newest)
        {
            if (build.IsInstalled && build.Read()?.Sha256 == newest && await IsReadyAsync(build, token)) return false;
            sources.Add(($"{Project}{build.Tag}/{Asset}", newest));
        }
        sources.Add(($"{AppInfo.Repository}/releases/download/{build.Kept}/{Asset}", build.Sha256));

        Exception? failure = null;
        foreach (var (url, sha256) in sources)
            try { await InstallAsync(build, url, sha256, owner, progress, token); return true; }
            catch (Exception ex) when (ex is HttpRequestException or InvalidDataException) { failure ??= ex; }
        throw failure!;
    }

    /// <summary>Checksum of the build Horizon publishes now. Null when that release is gone.</summary>
    private static async Task<string?> NewestAsync(HorizonBuild build, CancellationToken token)
    {
        try { return Digest(await Http.Client.GetStringAsync(Release + build.Tag, token), build); }
        catch (HttpRequestException) { return null; }
    }

    /// <summary>The dated build never changes, so only its known checksum is accepted.</summary>
    internal static string? Digest(string release, HorizonBuild build)
    {
        string? digest = (string?)JsonNode.Parse(release)?["assets"]?.AsArray().FirstOrDefault(x => (string?)x?["name"] == Asset)?["digest"];
        if (digest?.StartsWith("sha256:") != true) return null;
        return build.Tag == "nightly" || digest[7..] == build.Sha256 ? digest[7..] : null;
    }

    private async Task InstallAsync(HorizonBuild build, string url, string sha256, string owner, IProgress<JobProgress> progress, CancellationToken token)
    {
        string staging = AppPaths.NewStaging(), name = sha256[..12], folder = Path.Combine(build.Folder, name);
        try
        {
            string zip = Path.Combine(staging, Asset), unpacked = Path.Combine(staging, "build");
            await Http.DownloadAsync(url, zip, token, progress: x => progress.Report(new($"Baixando o Minecraft {build.Minecraft} em Rust", x)), sha256: sha256);
            progress.Report(new("Abrindo o pacote do Horizon..."));
            await Task.Run(() => Unpack(zip, unpacked, token), token);

            AppPaths.DeleteQuietly(folder);
            Directory.CreateDirectory(build.Folder);
            Directory.Move(unpacked, folder);
            var answer = await AskAsync(folder, token);
            if ((string?)answer["minecraft"] != build.Minecraft) throw new InvalidDataException($"O Horizon mais novo já é do Minecraft {answer["minecraft"]}.");
            await PrepareAsync(build, folder, staging, progress, token);
            AppPaths.DeleteQuietly(Path.Combine(folder, ".local")); // The preparer's copies of files the launcher already has.
            AppPaths.WriteAtomically(build.Record, JsonSerializer.Serialize(new InstalledHorizon(name, sha256, owner)));
            foreach (string old in Directory.GetDirectories(build.Folder).Where(x => x != folder && x != build.Resources)) AppPaths.DeleteQuietly(old);
        }
        catch when (build.Read()?.Folder != name) { AppPaths.DeleteQuietly(folder); throw; }
        finally { AppPaths.DeleteQuietly(staging); }
    }

    private static void Unpack(string zip, string folder, CancellationToken token)
    {
        using var archive = ZipFile.OpenRead(zip);
        var program = archive.Entries.FirstOrDefault(x => x.Name == Client) ?? throw new InvalidDataException("O pacote do Horizon não contém o jogo.");
        string prefix = program.FullName[..^program.Name.Length];
        foreach (var entry in archive.Entries.Where(x => x.Name.Length > 0 && x.FullName.StartsWith(prefix, StringComparison.Ordinal)))
        {
            token.ThrowIfCancellationRequested();
            string target = AppPaths.ResolveInside(folder, entry.FullName[prefix.Length..]);
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            entry.ExtractToFile(target, true);
        }
    }

    private static async Task<JsonNode> AskAsync(string folder, CancellationToken token)
    {
        var text = new StringBuilder();
        int code = await RunAsync(folder, ["--launch-api"], x => text.AppendLine(x), token);
        try { if (code == 0 && JsonNode.Parse(text.ToString()) is { } answer) return answer; }
        catch (JsonException) { }
        throw new InvalidDataException("O pacote do Horizon não respondeu como esperado.");
    }

    internal static async Task<bool> IsReadyAsync(HorizonBuild build, CancellationToken token) =>
        build.Program is { } folder && await RunAsync(folder, ["--check", "--output", build.Resources], null, token) == 0;

    /// <summary>Turns the player's own Minecraft files into what the Rust game reads. Java is only used here.</summary>
    internal async Task PrepareAsync(HorizonBuild build, string folder, string staging, IProgress<JobProgress> progress, CancellationToken token)
    {
        await game.InstallAsync(build.Minecraft, progress, token);
        string java = Path.GetDirectoryName(Path.GetDirectoryName(await game.GetJavaAsync(build.Minecraft, token)))!;
        var version = JsonNode.Parse(await File.ReadAllTextAsync(Path.Combine(AppPaths.Versions, build.Minecraft, build.Minecraft + ".json"), token));
        var server = version?["downloads"]?["server"] ?? throw new InvalidDataException("A Mojang não publicou o servidor desta versão, que a preparação usa.");
        string jar = Path.Combine(staging, "server.jar");
        await Http.DownloadAsync((string)server["url"]!, jar, token, (string?)server["sha1"], progress: x => progress.Report(new("Baixando os dados do Minecraft", x)));

        string text = "Preparando o jogo em Rust...";
        progress.Report(new(text));
        string? error = null;
        int code = await RunAsync(folder, ["--prepare", "--server-jar", jar, "--minecraft-dir", AppPaths.Minecraft, "--java-home", java, "--output", build.Resources, "--complete", "--progress", "json"], line =>
        {
            try
            {
                var said = JsonNode.Parse(line);
                if (said?["fraction"] is { } fraction) progress.Report(new(text, (double)fraction * 100));
                error = (string?)said?["error"] ?? error;
            }
            catch (JsonException) { }
        }, token);
        if (code != 0) throw new IOException("O Horizon não conseguiu preparar o jogo. " + error);
    }

    /// <summary>Opens the game with the player's account, handed over by standard input so no other program can read it.</summary>
    /// <param name="session">Null only in the tests: opens Horizon's single-player without an account.</param>
    internal static GameRun Start(HorizonBuild build, Installation item, MSession? session, LauncherSettings settings)
    {
        string folder = build.Program ?? throw new FileNotFoundException("O jogo em Rust não está instalado.");
        Directory.CreateDirectory(item.Directory);
        var process = new Process { StartInfo = new(Path.Combine(folder, Client)) { WorkingDirectory = item.Directory } };
        foreach (string argument in Arguments(build, item, session, settings)) process.StartInfo.ArgumentList.Add(argument);
        return GameRun.Start(process, Path.Combine(item.Directory, "launcher-logs"), session == null ? null : Session(session));
    }

    internal static string[] Arguments(HorizonBuild build, Installation item, MSession? session, LauncherSettings settings) =>
    [
        "--resources", build.Resources, "--game-dir", item.Directory, "--home", item.Directory,
        "--width", settings.ScreenWidth.ToString(), "--height", settings.ScreenHeight.ToString(),
        .. settings.FullScreen ? ["--fullscreen"] : Array.Empty<string>(),
        session == null ? "--developer-single-player" : "--session-stdin"
    ];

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
        using var process = Process.Start(start) ?? throw new IOException("O Horizon não abriu.");
        using var stop = token.Register(() => { try { process.Kill(true); } catch (InvalidOperationException) { } });
        var errors = process.StandardError.ReadToEndAsync(CancellationToken.None);
        while (await process.StandardOutput.ReadLineAsync(CancellationToken.None) is { } text) line?.Invoke(text);
        await errors;
        await process.WaitForExitAsync(CancellationToken.None);
        token.ThrowIfCancellationRequested();
        return process.ExitCode;
    }
}
