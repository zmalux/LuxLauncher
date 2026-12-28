using System.IO;
using System.IO.Compression;
using System.Text.Json;

namespace LuxLauncher.Core;

/// <summary>Turns a Modrinth (.mrpack) or CurseForge modpack into an installation of its own.</summary>
internal sealed class ModpackService(GameService game, LoaderService loaders, InstallationStore store)
{
    private static readonly string[] AllowedHosts = ["cdn.modrinth.com", "github.com", "raw.githubusercontent.com", "gitlab.com"];

    internal sealed record PackFile(string Path, string Url, string? Sha1, string? Sha512);
    internal sealed record Pack(string Name, string Minecraft, Loader Loader, string? LoaderEdition, IReadOnlyList<PackFile> Files, string[] Overrides);

    internal async Task<Installation> InstallAsync(CatalogSource source, CatalogItem item, string? minecraft, IProgress<JobProgress> progress, CancellationToken token)
    {
        string staging = AppPaths.NewStaging();
        try
        {
            var file = await source.GetFileAsync(item.Id, CatalogKind.Modpack, minecraft, null, token);
            string archive = await source.DownloadAsync(file, staging, p => progress.Report(new("Baixando " + item.Name, p)), token);
            var pack = await InstallFileAsync(archive, item.Name, source as CurseForgeSource, progress, token);
            await InstallationPicture.DownloadAsync(pack, item.IconUrl, token);
            return pack;
        }
        finally { AppPaths.DeleteQuietly(staging); }
    }

    internal async Task<Installation> InstallFileAsync(string archive, string? name, CurseForgeSource? curseForge, IProgress<JobProgress> progress, CancellationToken token)
    {
        using var zip = ZipFile.OpenRead(archive);
        var pack = zip.GetEntry("modrinth.index.json") is { } index ? ReadModrinth(ReadText(index))
            : zip.GetEntry("manifest.json") is { } manifest ? await ReadCurseForgeAsync(ReadText(manifest), curseForge, progress, token)
            : throw new InvalidDataException("Este arquivo não é um modpack do Modrinth nem do CurseForge.");

        string profile = pack.Loader == Loader.Vanilla ? pack.Minecraft
            : await loaders.InstallAsync(pack.Loader, pack.Minecraft, pack.LoaderEdition, game, progress, token);
        string staging = AppPaths.NewStaging();
        try
        {
            int done = 0;
            await Parallel.ForEachAsync(pack.Files, new ParallelOptions { MaxDegreeOfParallelism = 6, CancellationToken = token }, async (file, cancel) =>
            {
                await Http.DownloadAsync(file.Url, AppPaths.ResolveInside(staging, file.Path), cancel, file.Sha1, file.Sha512);
                int count = Interlocked.Increment(ref done);
                progress.Report(new($"Baixando o modpack: {count} de {pack.Files.Count} arquivos", count * 100.0 / pack.Files.Count));
            });
            foreach (string prefix in pack.Overrides) ExtractOverrides(zip, prefix, staging);

            // Registered only now, so a failed download never leaves half a modpack on the list.
            var item = store.Add(name ?? pack.Name, profile, pack.Minecraft, pack.Loader);
            Directory.Delete(item.Directory);
            Directory.Move(staging, item.Directory);
            return item;
        }
        finally { AppPaths.DeleteQuietly(staging); }
    }

    private static string ReadText(ZipArchiveEntry entry)
    {
        using var reader = new StreamReader(entry.Open());
        return reader.ReadToEnd();
    }

    internal static Pack ReadModrinth(string text)
    {
        using var json = JsonDocument.Parse(text);
        var needs = json.RootElement.GetProperty("dependencies");
        string minecraft = needs.GetProperty("minecraft").GetString()!;
        var loader = Loader.Vanilla;
        string? edition = null;
        foreach (var (key, value) in new[] { ("fabric-loader", Loader.Fabric), ("quilt-loader", Loader.Quilt), ("forge", Loader.Forge), ("neoforge", Loader.NeoForge) })
            if (needs.TryGetProperty(key, out var found)) (loader, edition) = (value, found.GetString());

        var files = new List<PackFile>();
        foreach (var file in json.RootElement.GetProperty("files").EnumerateArray())
        {
            if (file.TryGetProperty("env", out var env) && env.TryGetProperty("client", out var client) && client.GetString() == "unsupported") continue;
            string url = file.GetProperty("downloads").EnumerateArray().Select(x => x.GetString()!).FirstOrDefault(IsAllowed)
                ?? throw new InvalidDataException("O modpack aponta para um endereço de download não permitido.");
            var hashes = file.GetProperty("hashes");
            files.Add(new(file.GetProperty("path").GetString()!, url, hashes.GetProperty("sha1").GetString(), hashes.GetProperty("sha512").GetString()));
        }
        return new(json.RootElement.GetProperty("name").GetString() ?? "Modpack", minecraft, loader, edition, files, ["overrides/", "client-overrides/"]);
    }

    private static bool IsAllowed(string url) =>
        Uri.TryCreate(url, UriKind.Absolute, out var uri) && uri.Scheme == Uri.UriSchemeHttps && AllowedHosts.Contains(uri.Host);

    private static async Task<Pack> ReadCurseForgeAsync(string text, CurseForgeSource? source, IProgress<JobProgress> progress, CancellationToken token)
    {
        if (source == null) throw new InvalidOperationException("Modpacks do CurseForge precisam de uma chave em CURSEFORGE_API_KEY. Os do Modrinth (.mrpack) funcionam sem chave.");
        using var json = JsonDocument.Parse(text);
        var minecraft = json.RootElement.GetProperty("minecraft");
        string id = minecraft.GetProperty("modLoaders").EnumerateArray().Select(x => x.GetProperty("id").GetString()).FirstOrDefault(x => !string.IsNullOrEmpty(x)) ?? "";
        int dash = id.IndexOf('-');
        var loader = Loader.Vanilla;
        if (dash > 0 && !Enum.TryParse(id[..dash], true, out loader)) throw new InvalidDataException("O loader deste modpack não é suportado: " + id);

        var wanted = json.RootElement.GetProperty("files").EnumerateArray().ToArray();
        var files = new List<PackFile>();
        foreach (var file in wanted)
        {
            progress.Report(new($"Lendo o modpack: {files.Count} de {wanted.Length}", files.Count * 100.0 / wanted.Length));
            var found = await source.GetExactAsync(file.GetProperty("projectID").GetInt32().ToString(), file.GetProperty("fileID").GetInt32().ToString(), token);
            files.Add(new((found.Name.EndsWith(".zip", StringComparison.OrdinalIgnoreCase) ? "resourcepacks/" : "mods/") + Path.GetFileName(found.Name), found.Url, found.Sha1, null));
        }
        string overrides = json.RootElement.TryGetProperty("overrides", out var folder) ? folder.GetString() ?? "overrides" : "overrides";
        return new(json.RootElement.GetProperty("name").GetString() ?? "Modpack", minecraft.GetProperty("version").GetString()!, loader,
            dash > 0 ? id[(dash + 1)..] : null, files, [overrides.TrimEnd('/') + "/"]);
    }

    internal static void ExtractOverrides(ZipArchive zip, string prefix, string destination)
    {
        foreach (var entry in zip.Entries.Where(x => x.FullName.StartsWith(prefix, StringComparison.OrdinalIgnoreCase) && !x.FullName.EndsWith('/')))
        {
            string target = AppPaths.ResolveInside(destination, entry.FullName[prefix.Length..]);
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            entry.ExtractToFile(target, true);
        }
    }
}
