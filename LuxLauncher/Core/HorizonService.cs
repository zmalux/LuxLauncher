using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Text.Json;

namespace LuxLauncher.Core;

internal sealed record HorizonState(bool HasGame, bool HasAccount)
{
    internal bool Ready => HasGame && HasAccount;
}

/// <summary>
/// Starts Minecraft rewritten in Rust through the official Horizon launcher, as a separate program.
/// Horizon keeps its own sign-in and its own check that the account owns Java Edition.
/// </summary>
internal static class HorizonService
{
    internal const string MinecraftVersion = "26.3";
    internal const string Site = "https://github.com/horizon-rust/horizon";
    private const string Releases = "https://api.github.com/repos/horizon-rust/horizon/releases?per_page=30";
    private const string Asset = "horizon-launcher-windows-x64.zip";

    private static string Programs => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs");
    private static string OwnCopy => Path.Combine(AppPaths.Root, "Horizon", "horizon-launcher.exe");

    /// <summary>Horizon first, then Horizon Legacy, when they are on this PC.</summary>
    internal static IReadOnlyList<Installation> Find()
    {
        var found = new List<Installation>();
        string official = Path.Combine(Programs, "Horizon Launcher", "horizon-launcher.exe");
        if (!File.Exists(official)) official = OwnCopy;
        if (File.Exists(official)) found.Add(Describe("horizon", "Horizon", official));
        string legacy = Path.Combine(Programs, "Horizon Legacy", "horizon-launcher.exe");
        if (File.Exists(legacy)) found.Add(Describe("horizon-legacy", "Horizon Legacy", legacy));
        return found;
    }

    private static Installation Describe(string id, string name, string program) =>
        new() { Id = id, Name = name, Minecraft = MinecraftVersion, Loader = Loader.Horizon, Program = program };

    internal static async Task<HorizonState> CheckAsync(string program, CancellationToken token)
    {
        var (_, versions, _) = await RunAsync(program, ["versions", "--installed", "--json"], token);
        var (_, accounts, _) = await RunAsync(program, ["account", "list", "--json"], token);
        return new(HasItems(versions, "installed"), HasItems(accounts, "accounts"));
    }

    internal static bool HasItems(string text, string name)
    {
        try
        {
            using var json = JsonDocument.Parse(text);
            return json.RootElement.TryGetProperty(name, out var list) && list.ValueKind == JsonValueKind.Array && list.GetArrayLength() > 0;
        }
        catch (JsonException) { return false; }
    }

    /// <summary>Opens Horizon's own window, where the player signs in and downloads the game.</summary>
    internal static void OpenWindow(string program) =>
        Process.Start(new ProcessStartInfo(program) { UseShellExecute = true, WorkingDirectory = Path.GetDirectoryName(program)! })?.Dispose();

    internal static async Task PlayAsync(string program, CancellationToken token)
    {
        var (code, output, errors) = await RunAsync(program, ["play"], token);
        if (code == 0) return;
        string reason = (errors.Trim().Length > 0 ? errors : output).Trim();
        throw new IOException("O Horizon não abriu o jogo.\n" + reason[Math.Max(0, reason.Length - 500)..]);
    }

    internal static async Task InstallAsync(IProgress<JobProgress> progress, CancellationToken token)
    {
        progress.Report(new("Procurando a versão mais nova do Horizon..."));
        var (url, digest) = FindAsset(await Http.Client.GetStringAsync(Releases, token));
        string staging = AppPaths.NewStaging();
        try
        {
            string zip = Path.Combine(staging, Asset);
            await Http.DownloadAsync(url, zip, token, progress: p => progress.Report(new("Baixando o Horizon do GitHub oficial", p)));
            if (digest != null)
            {
                await using var file = File.OpenRead(zip);
                string actual = Convert.ToHexString(await System.Security.Cryptography.SHA256.HashDataAsync(file, token));
                if (!actual.Equals(digest, StringComparison.OrdinalIgnoreCase)) throw new InvalidDataException("O download do Horizon chegou corrompido.");
            }
            string folder = Path.GetDirectoryName(OwnCopy)!;
            Directory.CreateDirectory(folder);
            using var archive = ZipFile.OpenRead(zip);
            var program = archive.Entries.FirstOrDefault(x => x.Name.Equals("horizon-launcher.exe", StringComparison.OrdinalIgnoreCase))
                ?? throw new InvalidDataException("O pacote do Horizon não contém o programa esperado.");
            string prefix = program.FullName[..^program.Name.Length];
            foreach (var entry in archive.Entries.Where(x => x.Name.Length > 0 && x.FullName.StartsWith(prefix, StringComparison.Ordinal)))
            {
                string target = AppPaths.ResolveInside(folder, entry.FullName[prefix.Length..]);
                Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                entry.ExtractToFile(target, true);
            }
        }
        finally { AppPaths.DeleteQuietly(staging); }
    }

    internal static (string Url, string? Sha256) FindAsset(string releases)
    {
        using var json = JsonDocument.Parse(releases);
        foreach (var release in json.RootElement.EnumerateArray())
            foreach (var asset in release.GetProperty("assets").EnumerateArray())
                if (asset.GetProperty("name").GetString() == Asset)
                {
                    string? digest = asset.TryGetProperty("digest", out var d) ? d.GetString() : null;
                    return (asset.GetProperty("browser_download_url").GetString()!, digest?.StartsWith("sha256:") == true ? digest[7..] : null);
                }
        throw new InvalidOperationException("O Horizon não publicou um pacote para Windows.");
    }

    private static async Task<(int Code, string Output, string Errors)> RunAsync(string program, string[] arguments, CancellationToken token)
    {
        var start = new ProcessStartInfo(program)
        {
            UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = Path.GetDirectoryName(program)!,
            RedirectStandardOutput = true, RedirectStandardError = true
        };
        foreach (string argument in arguments) start.ArgumentList.Add(argument);
        using var process = Process.Start(start) ?? throw new IOException("O Horizon não abriu.");
        var output = process.StandardOutput.ReadToEndAsync(CancellationToken.None);
        var errors = process.StandardError.ReadToEndAsync(CancellationToken.None);
        await process.WaitForExitAsync(token);
        return (process.ExitCode, await output, await errors);
    }
}
