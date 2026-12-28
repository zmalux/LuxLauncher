using System.Collections.Concurrent;
using System.IO;
using System.Security.Cryptography;
using System.Text.Json;

namespace LuxLauncher.Core;

/// <summary>One published file and the project it belongs to.</summary>
public sealed record ModrinthFile(string ProjectId, string VersionId, string Version, bool IsRelease, DateTimeOffset Published,
    string Name, string Url, string Sha1, string Sha512, long Size)
{
    public string Title { get; init; } = "";
    public string? IconUrl { get; init; }
    public string ClientSide { get; init; } = "required";
    public string ServerSide { get; init; } = "required";
}

/// <summary>Recognises by hash the files of an installation, and finds newer editions for the same game version and loader.</summary>
internal sealed class ContentService
{
    private const string Api = "https://api.modrinth.com/v2/";
    private readonly ConcurrentDictionary<string, string> hashes = new();
    private readonly ConcurrentDictionary<string, ModrinthFile?> known = new();

    /// <summary>Fills in name, picture and version. Files Modrinth doesn't have keep their file name.</summary>
    internal async Task DescribeAsync(IReadOnlyList<ContentItem> items, CancellationToken token)
    {
        var bySha = await HashAsync(items, token);
        string[] missing = [.. bySha.Keys.Where(x => !known.ContainsKey(x))];
        if (missing.Length > 0)
        {
            using var json = JsonDocument.Parse(await Http.PostJsonAsync(Api + "version_files", new { hashes = missing, algorithm = "sha1" }, token));
            var found = json.RootElement.EnumerateObject().Select(x => Read(x.Value, x.Name)).OfType<ModrinthFile>().ToArray();
            var projects = await GetProjectsAsync([.. found.Select(x => x.ProjectId).Distinct()], token);
            foreach (var file in found)
                known[file.Sha1] = projects.TryGetValue(file.ProjectId, out var p) ? file with { Title = p.Title, IconUrl = p.Icon, ClientSide = p.Client, ServerSide = p.Server } : file with { Title = file.Name };
            foreach (string hash in missing) known.TryAdd(hash, null);
        }
        foreach (var (sha, same) in bySha) foreach (var item in same) item.Known = known[sha];
    }

    internal async Task FindUpdatesAsync(IReadOnlyList<ContentItem> items, Installation into, CancellationToken token)
    {
        // A finished release is never replaced by a beta, so both kinds are asked for apart.
        foreach (var group in items.Where(x => x.Known != null).GroupBy(x => (x.Kind, x.Known!.IsRelease)))
        {
            var ask = new Dictionary<string, object>
            {
                ["hashes"] = group.Select(x => x.Known!.Sha1).Distinct().ToArray(), ["algorithm"] = "sha1",
                ["game_versions"] = new[] { into.Minecraft },
                ["loaders"] = group.Key.Kind switch
                {
                    CatalogKind.Mod => ModrinthSource.LoaderIds(into.Loader),
                    CatalogKind.Shader => ["iris", "optifine", "canvas", "vanilla"],
                    _ => ["minecraft"]
                }
            };
            if (group.Key.IsRelease) ask["version_types"] = new[] { "release" };
            using var json = JsonDocument.Parse(await Http.PostJsonAsync(Api + "version_files/update", ask, token));
            foreach (var item in group)
            {
                item.Update = null;
                if (!json.RootElement.TryGetProperty(item.Known!.Sha1, out var version) || Read(version, null) is not { } newest) continue;
                if (newest.VersionId != item.Known.VersionId && newest.Published > item.Known.Published && (newest.IsRelease || !item.Known.IsRelease)) item.Update = newest;
            }
        }
    }

    /// <summary>Downloads the newer file first, so a failed download leaves the old one in place.</summary>
    internal static async Task UpdateAsync(ContentItem item, IProgress<JobProgress> progress, CancellationToken token)
    {
        var next = item.Update ?? throw new InvalidOperationException("Este arquivo já está na versão mais nova.");
        string target = AppPaths.ResolveInside(Path.GetDirectoryName(item.Path)!, Path.GetFileName(next.Name)) + (item.Enabled ? "" : ContentItem.Off);
        await Http.DownloadAsync(next.Url, target, token, next.Sha1, next.Sha512, p => progress.Report(new("Atualizando " + item.Title, p)));
        if (!target.Equals(item.Path, StringComparison.OrdinalIgnoreCase)) File.Delete(item.Path);
    }

    private async Task<Dictionary<string, List<ContentItem>>> HashAsync(IReadOnlyList<ContentItem> items, CancellationToken token)
    {
        var bySha = new Dictionary<string, List<ContentItem>>();
        foreach (var item in items)
        {
            var file = new FileInfo(item.Path);
            string key = $"{file.DirectoryName}|{item.FileName}|{file.Length}|{file.LastWriteTimeUtc.Ticks}";
            if (!hashes.TryGetValue(key, out string? sha))
            {
                await using var stream = file.OpenRead();
                hashes[key] = sha = Convert.ToHexStringLower(await SHA1.HashDataAsync(stream, token));
            }
            if (!bySha.TryGetValue(sha, out var same)) bySha[sha] = same = [];
            same.Add(item);
        }
        return bySha;
    }

    /// <param name="sha1">The file wanted; without it, the main file of the version.</param>
    internal static ModrinthFile? Read(JsonElement version, string? sha1)
    {
        var files = version.GetProperty("files").EnumerateArray().ToArray();
        if (files.Length == 0) return null;
        var file = sha1 != null ? files.FirstOrDefault(x => x.GetProperty("hashes").GetProperty("sha1").GetString() == sha1, files[0])
            : files.FirstOrDefault(x => x.GetProperty("primary").GetBoolean(), files[0]);
        var hash = file.GetProperty("hashes");
        return new(version.GetProperty("project_id").GetString()!, version.GetProperty("id").GetString()!, version.GetProperty("version_number").GetString() ?? "",
            version.GetProperty("version_type").GetString() == "release", version.GetProperty("date_published").GetDateTimeOffset(),
            file.GetProperty("filename").GetString()!, file.GetProperty("url").GetString()!, hash.GetProperty("sha1").GetString()!, hash.GetProperty("sha512").GetString()!, file.GetProperty("size").GetInt64());
    }

    private static async Task<Dictionary<string, (string Title, string? Icon, string Client, string Server)>> GetProjectsAsync(string[] ids, CancellationToken token)
    {
        var projects = new Dictionary<string, (string, string?, string, string)>();
        foreach (string[] some in ids.Chunk(100))
        {
            using var json = JsonDocument.Parse(await Http.Client.GetStringAsync(Api + "projects?ids=" + Uri.EscapeDataString(JsonSerializer.Serialize(some)), token));
            foreach (var x in json.RootElement.EnumerateArray())
                projects[x.GetProperty("id").GetString()!] = (x.GetProperty("title").GetString() ?? "", x.GetProperty("icon_url").GetString() is { Length: > 0 } icon ? icon : null,
                    x.GetProperty("client_side").GetString() ?? "required", x.GetProperty("server_side").GetString() ?? "required");
        }
        return projects;
    }
}
