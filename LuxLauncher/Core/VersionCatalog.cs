using System.IO;
using System.Net.Http;
using System.Text.Json;

namespace LuxLauncher.Core;

public sealed record GameVersion(string Id, string Type, DateTimeOffset Released)
{
    public string TypeText => Type switch { "release" => "Versão estável", "snapshot" => "Snapshot", "old_beta" => "Beta antiga", "old_alpha" => "Alpha antiga", _ => Type };
    public string DateText => Released.LocalDateTime.ToString("dd/MM/yyyy");
    public override string ToString() => Id;
}

public sealed record PatchNote(string Title, string Version, string? ImageUrl, string Summary, DateTimeOffset Date)
{
    public string DateText => Date.LocalDateTime.ToString("dd/MM/yyyy");
    public string PageUrl => "https://www.minecraft.net/pt-br/article/minecraft-java-edition-" + Version.Replace('.', '-');
}

/// <summary>Everything Mojang publishes, from rd-132211 to the newest snapshot. The last answer is kept for playing offline.</summary>
internal sealed class VersionCatalog
{
    private const string ManifestUrl = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
    private const string NotesUrl = "https://launchercontent.mojang.com/v2/javaPatchNotes.json";
    private Task<Manifest>? loading;

    internal sealed record Manifest(string LatestRelease, string LatestSnapshot, IReadOnlyList<GameVersion> Versions);

    internal Task<Manifest> GetAsync()
    {
        if (loading is null || loading.IsFaulted || loading.IsCanceled) loading = LoadAsync();
        return loading;
    }

    private static async Task<Manifest> LoadAsync() => Parse(await FetchAsync(ManifestUrl, "versions.json"));

    internal static Manifest Parse(string text)
    {
        using var json = JsonDocument.Parse(text);
        var latest = json.RootElement.GetProperty("latest");
        return new(latest.GetProperty("release").GetString()!, latest.GetProperty("snapshot").GetString()!,
            json.RootElement.GetProperty("versions").EnumerateArray().Select(x => new GameVersion(
                x.GetProperty("id").GetString()!, x.GetProperty("type").GetString()!, x.GetProperty("releaseTime").GetDateTimeOffset())).ToArray());
    }

    internal static async Task<IReadOnlyList<PatchNote>> GetNotesAsync(int count)
    {
        using var json = JsonDocument.Parse(await FetchAsync(NotesUrl, "notes.json"));
        return json.RootElement.GetProperty("entries").EnumerateArray().Where(x => x.GetProperty("type").GetString() == "release").Take(count).Select(x =>
        {
            string? image = x.TryGetProperty("image", out var i) && i.TryGetProperty("url", out var u) ? u.GetString() : null;
            return new PatchNote(x.GetProperty("title").GetString() ?? "", x.GetProperty("version").GetString() ?? "",
                image == null ? null : "https://launchercontent.mojang.com" + image,
                x.TryGetProperty("shortText", out var s) ? s.GetString() ?? "" : "", x.GetProperty("date").GetDateTimeOffset());
        }).ToArray();
    }

    private static async Task<string> FetchAsync(string url, string cacheName)
    {
        string cache = Path.Combine(AppPaths.Cache, cacheName);
        try
        {
            using var limit = new CancellationTokenSource(TimeSpan.FromSeconds(20));
            string text = await Http.Client.GetStringAsync(url, limit.Token);
            AppPaths.WriteAtomically(cache, text);
            return text;
        }
        catch (Exception ex) when (ex is HttpRequestException or OperationCanceledException && File.Exists(cache))
        {
            return await File.ReadAllTextAsync(cache);
        }
    }
}
