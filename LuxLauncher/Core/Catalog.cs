using System.IO;
using System.IO.Compression;
using System.Net;
using System.Net.Http;
using System.Text.Json;

namespace LuxLauncher.Core;

public enum CatalogKind { Mod, Modpack, ResourcePack, Shader, World }

public enum CatalogSort { Relevance, Downloads, Updated, Newest }

public sealed record CatalogItem(string Id, string Name, string Author, string Summary, string? IconUrl, double Downloads, CatalogKind Kind, string PageUrl)
{
    /// <summary>The installation being filled already has it.</summary>
    public bool IsInstalled { get; init; }
    public string DownloadsText => Downloads switch
    {
        >= 1_000_000 => $"{Downloads / 1_000_000:0.#} mi de downloads", >= 1_000 => $"{Downloads / 1_000:0.#} mil downloads", _ => $"{Downloads:0} downloads"
    };
}

/// <param name="Requires">Projects this file needs to run.</param>
internal sealed record CatalogFile(string Name, string Url, string? Sha1, string? Sha512, IReadOnlyList<string> Requires);

internal abstract class CatalogSource
{
    internal abstract string Name { get; }
    internal abstract Task<IReadOnlyList<CatalogItem>> SearchAsync(string query, CatalogKind kind, string? minecraft, Loader? loader, CatalogSort sort, int skip, CancellationToken token);
    internal abstract Task<CatalogFile> GetFileAsync(string id, CatalogKind kind, string? minecraft, Loader? loader, CancellationToken token);

    internal async Task<string> DownloadAsync(CatalogFile file, string folder, Action<double>? progress, CancellationToken token)
    {
        string target = AppPaths.ResolveInside(folder, Path.GetFileName(file.Name));
        if (!File.Exists(target)) await Http.DownloadAsync(file.Url, target, token, file.Sha1, file.Sha512, progress);
        return target;
    }

    /// <summary>Puts the item in the installation, along with the mods it requires. Returns how many files were added.</summary>
    internal async Task<int> InstallAsync(CatalogItem item, Installation into, IProgress<JobProgress> progress, CancellationToken token)
    {
        string folder = Path.Combine(into.Directory, InstallationFiles.FolderOf(item.Kind));
        Directory.CreateDirectory(folder);
        if (item.Kind == CatalogKind.World)
        {
            string staging = AppPaths.NewStaging();
            try
            {
                var world = await GetFileAsync(item.Id, item.Kind, into.Minecraft, null, token);
                string zip = await DownloadAsync(world, staging, p => progress.Report(new("Baixando " + item.Name, p)), token);
                ExtractWorld(zip, folder);
                return 1;
            }
            finally { AppPaths.DeleteQuietly(staging); }
        }

        Loader? loader = item.Kind == CatalogKind.Mod ? into.Loader : null;
        var pending = new Queue<string>([item.Id]);
        var seen = new HashSet<string> { item.Id };
        int added = 0;
        while (pending.TryDequeue(out string? id))
        {
            var file = await GetFileAsync(id, item.Kind, into.Minecraft, loader, token);
            if (!File.Exists(Path.Combine(folder, Path.GetFileName(file.Name)))) added++;
            await DownloadAsync(file, folder, p => progress.Report(new("Baixando " + file.Name, p)), token);
            foreach (string required in file.Requires) if (seen.Add(required)) pending.Enqueue(required);
        }
        return added;
    }

    internal static void ExtractWorld(string archive, string saves)
    {
        using var zip = ZipFile.OpenRead(archive);
        // Some worlds are zipped without their own folder; level.dat at the root shows it.
        string folder = zip.GetEntry("level.dat") == null ? saves : Path.Combine(saves, Path.GetFileNameWithoutExtension(archive));
        foreach (var entry in zip.Entries.Where(x => !x.FullName.EndsWith('/')))
        {
            string target = AppPaths.ResolveInside(folder, entry.FullName);
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            entry.ExtractToFile(target, false);
        }
    }

    internal const int PageSize = 40;
}

internal sealed class ModrinthSource : CatalogSource
{
    private const string Api = "https://api.modrinth.com/v2/";
    internal override string Name => "Modrinth";

    /// <summary>Quilt also runs Fabric mods.</summary>
    internal static string[] LoaderIds(Loader loader) => loader == Loader.Quilt ? ["quilt", "fabric"] : [loader.ToString().ToLowerInvariant()];

    private static string TypeOf(CatalogKind kind) => kind switch
    {
        CatalogKind.Modpack => "modpack", CatalogKind.ResourcePack => "resourcepack", CatalogKind.Shader => "shader", CatalogKind.Mod => "mod",
        _ => throw new NotSupportedException("O Modrinth não tem mundos.")
    };

    internal override async Task<IReadOnlyList<CatalogItem>> SearchAsync(string query, CatalogKind kind, string? minecraft, Loader? loader, CatalogSort sort, int skip, CancellationToken token)
    {
        var facets = new List<string[]> { new[] { "project_type:" + TypeOf(kind) } };
        if (minecraft != null) facets.Add(["versions:" + minecraft]);
        if (kind == CatalogKind.Mod && loader is { } wanted) facets.Add([.. LoaderIds(wanted).Select(x => "categories:" + x)]);
        using var json = JsonDocument.Parse(await Http.Client.GetStringAsync(
            $"{Api}search?limit={PageSize}&offset={skip}&index={(sort == CatalogSort.Relevance && query.Trim().Length == 0 ? "downloads" : sort.ToString().ToLowerInvariant())}&query={Uri.EscapeDataString(query.Trim())}&facets={Uri.EscapeDataString(JsonSerializer.Serialize(facets))}", token));
        return json.RootElement.GetProperty("hits").EnumerateArray().Select(x => new CatalogItem(
            x.GetProperty("project_id").GetString()!, x.GetProperty("title").GetString() ?? "", x.GetProperty("author").GetString() ?? "",
            x.GetProperty("description").GetString() ?? "", x.TryGetProperty("icon_url", out var icon) && icon.GetString() is { Length: > 0 } url ? url : null,
            x.GetProperty("downloads").GetDouble(), kind, $"https://modrinth.com/{TypeOf(kind)}/{x.GetProperty("slug").GetString()}")).ToArray();
    }

    internal override async Task<CatalogFile> GetFileAsync(string id, CatalogKind kind, string? minecraft, Loader? loader, CancellationToken token)
    {
        var filters = new List<string>();
        if (minecraft != null) filters.Add("game_versions=" + Uri.EscapeDataString(JsonSerializer.Serialize(new[] { minecraft })));
        if (kind == CatalogKind.Mod && loader is { } wanted)
            filters.Add("loaders=" + Uri.EscapeDataString(JsonSerializer.Serialize(LoaderIds(wanted))));
        using var json = JsonDocument.Parse(await Http.Client.GetStringAsync($"{Api}project/{Uri.EscapeDataString(id)}/version?{string.Join('&', filters)}", token));
        var versions = json.RootElement.EnumerateArray().ToArray();
        if (versions.Length == 0) throw new InvalidOperationException($"\"{id}\" não tem um arquivo para Minecraft {minecraft}" + (loader is { } l ? " com " + l : "") + ".");
        // The API answers newest first; a finished release is better than a newer beta.
        var version = versions.FirstOrDefault(x => x.GetProperty("version_type").GetString() == "release", versions[0]);
        var files = version.GetProperty("files").EnumerateArray().ToArray();
        var file = files.FirstOrDefault(x => x.GetProperty("primary").GetBoolean(), files[0]);
        var hashes = file.GetProperty("hashes");
        var requires = kind != CatalogKind.Mod ? [] : version.GetProperty("dependencies").EnumerateArray()
            .Where(x => x.GetProperty("dependency_type").GetString() == "required" && x.GetProperty("project_id").ValueKind == JsonValueKind.String)
            .Select(x => x.GetProperty("project_id").GetString()!).ToArray();
        return new(file.GetProperty("filename").GetString()!, file.GetProperty("url").GetString()!,
            hashes.TryGetProperty("sha1", out var sha1) ? sha1.GetString() : null, hashes.TryGetProperty("sha512", out var sha512) ? sha512.GetString() : null, requires);
    }
}

/// <summary>Only offered when the player has a CurseForge API key in CURSEFORGE_API_KEY.</summary>
internal sealed class CurseForgeSource(string key) : CatalogSource
{
    internal override string Name => "CurseForge";

    internal static CurseForgeSource? FromEnvironment() =>
        Environment.GetEnvironmentVariable("CURSEFORGE_API_KEY")?.Trim() is { Length: > 0 } key ? new(key) : null;

    private async Task<JsonDocument> GetAsync(string path, CancellationToken token)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, "https://api.curseforge.com/v1/" + path);
        request.Headers.Add("x-api-key", key);
        using var response = await Http.Client.SendAsync(request, token);
        if (response.StatusCode is HttpStatusCode.Unauthorized or HttpStatusCode.Forbidden)
            throw new InvalidOperationException("O CurseForge recusou a chave configurada em CURSEFORGE_API_KEY.");
        response.EnsureSuccessStatusCode();
        return JsonDocument.Parse(await response.Content.ReadAsStringAsync(token));
    }

    private static int ClassOf(CatalogKind kind) => kind switch
    {
        CatalogKind.Modpack => 4471, CatalogKind.ResourcePack => 12, CatalogKind.Shader => 6552, CatalogKind.World => 17, _ => 6
    };

    private static string LoaderFilter(CatalogKind kind, Loader? loader) => kind != CatalogKind.Mod ? "" : loader switch
    {
        Loader.Forge => "&modLoaderType=1", Loader.Fabric => "&modLoaderType=4", Loader.Quilt => "&modLoaderType=5", Loader.NeoForge => "&modLoaderType=6", _ => ""
    };

    private static string VersionFilter(string? minecraft) => minecraft == null ? "" : "&gameVersion=" + Uri.EscapeDataString(minecraft);

    internal override async Task<IReadOnlyList<CatalogItem>> SearchAsync(string query, CatalogKind kind, string? minecraft, Loader? loader, CatalogSort sort, int skip, CancellationToken token)
    {
        int field = sort switch { CatalogSort.Downloads => 6, CatalogSort.Updated => 3, CatalogSort.Newest => 11, _ => 2 };
        using var json = await GetAsync($"mods/search?gameId=432&classId={ClassOf(kind)}&sortField={field}&sortOrder=desc&pageSize={PageSize}&index={skip}&searchFilter={Uri.EscapeDataString(query.Trim())}" +
            VersionFilter(minecraft) + (minecraft == null ? "" : LoaderFilter(kind, loader)), token);
        return json.RootElement.GetProperty("data").EnumerateArray().Select(x => new CatalogItem(
            x.GetProperty("id").GetInt32().ToString(), x.GetProperty("name").GetString() ?? "",
            x.TryGetProperty("authors", out var authors) && authors.GetArrayLength() > 0 ? authors[0].GetProperty("name").GetString() ?? "" : "",
            x.GetProperty("summary").GetString() ?? "",
            x.TryGetProperty("logo", out var logo) && logo.ValueKind == JsonValueKind.Object ? logo.GetProperty("thumbnailUrl").GetString() : null,
            x.GetProperty("downloadCount").GetDouble(), kind,
            x.TryGetProperty("links", out var links) ? links.GetProperty("websiteUrl").GetString() ?? "https://www.curseforge.com/minecraft" : "https://www.curseforge.com/minecraft")).ToArray();
    }

    internal override async Task<CatalogFile> GetFileAsync(string id, CatalogKind kind, string? minecraft, Loader? loader, CancellationToken token)
    {
        using var json = await GetAsync($"mods/{id}/files?pageSize=50{VersionFilter(minecraft)}{LoaderFilter(kind, loader)}", token);
        var files = json.RootElement.GetProperty("data").EnumerateArray().OrderByDescending(x => x.GetProperty("fileDate").GetDateTimeOffset()).ToArray();
        if (files.Length == 0) throw new InvalidOperationException("Nenhum arquivo compatível foi encontrado para esta versão.");
        return await DescribeAsync(id, files[0], token);
    }

    internal async Task<CatalogFile> GetExactAsync(string project, string file, CancellationToken token)
    {
        using var json = await GetAsync($"mods/{project}/files/{file}", token);
        return await DescribeAsync(project, json.RootElement.GetProperty("data"), token);
    }

    private async Task<CatalogFile> DescribeAsync(string project, JsonElement file, CancellationToken token)
    {
        string id = file.GetProperty("id").GetInt32().ToString();
        string? url = file.TryGetProperty("downloadUrl", out var direct) ? direct.GetString() : null;
        if (string.IsNullOrEmpty(url))
        {
            using var answer = await GetAsync($"mods/{project}/files/{id}/download-url", token);
            url = answer.RootElement.GetProperty("data").GetString();
        }
        if (string.IsNullOrEmpty(url)) throw new InvalidOperationException("O autor deste projeto não permite downloads fora do CurseForge.");
        string? sha1 = !file.TryGetProperty("hashes", out var hashes) ? null : hashes.EnumerateArray()
            .Where(x => x.GetProperty("algo").GetInt32() == 1).Select(x => x.GetProperty("value").GetString()).FirstOrDefault();
        var requires = !file.TryGetProperty("dependencies", out var dependencies) ? [] : dependencies.EnumerateArray()
            .Where(x => x.GetProperty("relationType").GetInt32() == 3).Select(x => x.GetProperty("modId").GetInt32().ToString()).ToArray();
        return new(file.GetProperty("fileName").GetString() ?? id + ".jar", url, sha1, null, requires);
    }
}
