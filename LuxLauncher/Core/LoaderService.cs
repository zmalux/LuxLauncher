using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Text.Json.Nodes;
using System.Xml.Linq;
using CmlLib.Core;
using CmlLib.Core.ModLoaders.FabricMC;
using CmlLib.Core.ModLoaders.QuiltMC;

namespace LuxLauncher.Core;

/// <summary>Finds and installs Fabric, Quilt, Forge and NeoForge for a game version.</summary>
internal sealed class LoaderService
{
    private const string ForgeMaven = "https://maven.minecraftforge.net/net/minecraftforge/forge/";
    private const string NeoForgeMaven = "https://maven.neoforged.net/releases/net/neoforged/neoforge/";
    private readonly Dictionary<Loader, Task<IReadOnlyCollection<string>>> published = [];

    /// <summary>The loaders published for this version. One whose server doesn't answer is left out.</summary>
    internal async Task<IReadOnlySet<Loader>> GetAvailableAsync(string minecraft)
    {
        Loader[] all = [Loader.Fabric, Loader.Quilt, Loader.Forge, Loader.NeoForge];
        var found = await Task.WhenAll(all.Select(async loader =>
        {
            try
            {
                var versions = await PublishedAsync(loader);
                return loader is Loader.Fabric or Loader.Quilt ? versions.Contains(minecraft) : Newest(versions, Prefix(loader, minecraft)) != null;
            }
            catch (Exception ex) when (ex is not OutOfMemoryException) { return false; }
        }));
        return all.Where((_, i) => found[i]).ToHashSet();
    }

    private Task<IReadOnlyCollection<string>> PublishedAsync(Loader loader)
    {
        if (published.TryGetValue(loader, out var known) && !known.IsFaulted && !known.IsCanceled) return known;
        return published[loader] = loader switch
        {
            Loader.Fabric => new FabricInstaller(Http.Client).GetSupportedVersionNames(),
            Loader.Quilt => new QuiltInstaller(Http.Client).GetSupportedVersionNames(),
            Loader.Forge => MavenAsync(ForgeMaven),
            Loader.NeoForge => MavenAsync(NeoForgeMaven),
            _ => throw new ArgumentOutOfRangeException(nameof(loader))
        };
    }

    private static async Task<IReadOnlyCollection<string>> MavenAsync(string root) => XDocument
        .Parse(await Http.Client.GetStringAsync(root + "maven-metadata.xml"))
        .Descendants("version").Select(x => x.Value.Trim()).ToArray();

    internal static string Prefix(Loader loader, string minecraft)
    {
        if (loader == Loader.Forge) return minecraft + "-";
        if (!minecraft.StartsWith("1.", StringComparison.Ordinal))
            return minecraft.Count(c => c == '.') == 1 ? minecraft + ".0." : minecraft + ".";
        string rest = minecraft[2..];
        return rest.Contains('.') ? rest + "." : rest + ".0.";
    }

    /// <summary>Newest edition with this prefix, by number: the servers don't list them in order. Stable editions win.</summary>
    internal static string? Newest(IEnumerable<string> versions, string prefix) => versions
        .Where(x => x.StartsWith(prefix, StringComparison.Ordinal))
        .OrderBy(x => !x.Contains("alpha") && !x.Contains("beta"))
        .ThenBy(x => x[prefix.Length..].Split('-')[0], Comparer<string>.Create(CompareNumbers))
        .LastOrDefault();

    private static int CompareNumbers(string? left, string? right)
    {
        int[] a = Numbers(left), b = Numbers(right);
        for (int i = 0; i < Math.Max(a.Length, b.Length); i++)
        {
            int order = (i < a.Length ? a[i] : 0).CompareTo(i < b.Length ? b[i] : 0);
            if (order != 0) return order;
        }
        return 0;
        static int[] Numbers(string? x) => (x ?? "").Split('.').Select(part => int.TryParse(part, out int n) ? n : 0).ToArray();
    }

    /// <summary>Installs the loader and returns the profile that starts it. Without an edition, the newest is used.</summary>
    internal async Task<string> InstallAsync(Loader loader, string minecraft, string? edition, GameService game,
        IProgress<JobProgress> progress, CancellationToken token)
    {
        progress.Report(new($"Procurando {loader} para Minecraft {minecraft}..."));
        var path = new MinecraftPath(AppPaths.Minecraft);
        if (loader == Loader.Fabric)
        {
            var fabric = new FabricInstaller(Http.Client);
            edition ??= Newest((await fabric.GetLoaders(minecraft)).Select(x => x.Version ?? ""), "");
            return await fabric.Install(minecraft, edition ?? throw Unpublished(loader, minecraft), path);
        }
        if (loader == Loader.Quilt)
        {
            var quilt = new QuiltInstaller(Http.Client);
            edition ??= Newest((await quilt.GetLoaders(minecraft)).Select(x => x.Version ?? ""), "");
            return await quilt.Install(minecraft, edition ?? throw Unpublished(loader, minecraft), path);
        }

        string root = loader == Loader.Forge ? ForgeMaven : NeoForgeMaven;
        string full = edition != null ? loader != Loader.Forge ? edition
                // Forge for 1.7 to 1.9 repeats the game version at the end of its name.
                : (await PublishedAsync(loader)).FirstOrDefault(x => x == $"{minecraft}-{edition}" || x.StartsWith($"{minecraft}-{edition}-")) ?? $"{minecraft}-{edition}"
            : Newest(await PublishedAsync(loader), Prefix(loader, minecraft))
              ?? throw Unpublished(loader, minecraft);
        // The installer patches the original game, so the game and its Java come first.
        await game.InstallAsync(minecraft, progress, token);
        string java = await game.GetJavaAsync(minecraft, token);
        string staging = AppPaths.NewStaging();
        try
        {
            string installer = Path.Combine(staging, "installer.jar");
            string name = loader == Loader.Forge ? "forge" : "neoforge";
            await Http.DownloadAsync($"{root}{full}/{name}-{full}-installer.jar", installer, token,
                progress: p => progress.Report(new($"Baixando {loader} {full}", p)));
            progress.Report(new($"Instalando {loader} {full}. Isso pode levar alguns minutos..."));
            return await RunInstallerAsync(loader.ToString(), installer, minecraft, java, token);
        }
        finally { AppPaths.DeleteQuietly(staging); }
    }

    private static InvalidOperationException Unpublished(Loader loader, string minecraft) => new($"{loader} ainda não tem uma edição para Minecraft {minecraft}.");

    private static async Task<string> RunInstallerAsync(string name, string installer, string minecraft, string java, CancellationToken token)
    {
        string id;
        using (var zip = ZipFile.OpenRead(installer))
        {
            var profile = await ReadJsonAsync(zip, "install_profile.json", token);
            // Installers for 1.12 and older have no command line, so their two files are placed here.
            if (profile["versionInfo"] is JsonObject old) return PlaceOldForge(zip, profile, old, minecraft);
            string file = ((string?)profile["json"] ?? "version.json").TrimStart('/');
            id = (string?)(await ReadJsonAsync(zip, file, token))["id"] ?? throw new InvalidDataException("O instalador não informou o perfil.");
        }

        string profiles = Path.Combine(AppPaths.Minecraft, "launcher_profiles.json");
        if (!File.Exists(profiles)) await File.WriteAllTextAsync(profiles, "{\"profiles\":{},\"settings\":{},\"version\":3}", token);
        var (code, output) = await RunJavaAsync(java, AppPaths.Minecraft, ["-jar", installer, "--installClient", AppPaths.Minecraft], token);
        if (code != 0) throw new IOException($"{name} não concluiu a instalação.\n{output[Math.Max(0, output.Length - 700)..].Trim()}");
        if (!File.Exists(Path.Combine(AppPaths.Versions, id, id + ".json"))) throw new IOException($"{name} terminou sem criar o perfil {id}.");
        return id;
    }

    private static async Task<JsonNode> ReadJsonAsync(ZipArchive zip, string name, CancellationToken token)
    {
        var entry = zip.GetEntry(name) ?? throw new InvalidDataException("O instalador baixado não é reconhecido.");
        await using var stream = entry.Open();
        return await JsonNode.ParseAsync(stream, cancellationToken: token) ?? throw new InvalidDataException("O instalador baixado está vazio.");
    }

    private static string PlaceOldForge(ZipArchive zip, JsonNode profile, JsonObject version, string minecraft)
    {
        string id = (string)version["id"]!;
        string[] maven = ((string)profile["install"]!["path"]!).Split(':');
        string universal = (string)profile["install"]!["filePath"]!;
        string library = AppPaths.ResolveInside(Path.Combine(AppPaths.Minecraft, "libraries"),
            $"{maven[0].Replace('.', '/')}/{maven[1]}/{maven[2]}/{maven[1]}-{maven[2]}.jar");
        Directory.CreateDirectory(Path.GetDirectoryName(library)!);
        (zip.GetEntry(universal) ?? throw new InvalidDataException("O instalador do Forge está incompleto.")).ExtractToFile(library, true);

        version["inheritsFrom"] ??= minecraft;
        foreach (var item in version["libraries"]?.AsArray() ?? [])
            if (item?["url"] is JsonValue url && ((string)url!).Contains("files.minecraftforge.net"))
                item["url"] = "https://maven.minecraftforge.net/";
        string json = AppPaths.ResolveInside(AppPaths.Versions, id + "/" + id + ".json");
        AppPaths.WriteAtomically(json, version.ToJsonString());
        return id;
    }

    internal static async Task<(int Code, string Output)> RunJavaAsync(string java, string directory, IEnumerable<string> arguments, CancellationToken token)
    {
        var start = new ProcessStartInfo(java)
        {
            UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = directory,
            RedirectStandardOutput = true, RedirectStandardError = true
        };
        foreach (string argument in arguments) start.ArgumentList.Add(argument);
        using var process = Process.Start(start) ?? throw new IOException("Não foi possível iniciar o instalador.");
        var output = process.StandardOutput.ReadToEndAsync(CancellationToken.None);
        var errors = process.StandardError.ReadToEndAsync(CancellationToken.None);
        try { await process.WaitForExitAsync(token); }
        catch (OperationCanceledException)
        {
            if (!process.HasExited) process.Kill(true);
            throw;
        }
        return (process.ExitCode, await output + await errors);
    }
}
