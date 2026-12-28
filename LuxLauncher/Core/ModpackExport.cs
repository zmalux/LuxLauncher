using System.IO;
using System.IO.Compression;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace LuxLauncher.Core;

internal sealed record PackDetails(string Name, string Version, string Summary);
/// <param name="Linked">Files the pack downloads from Modrinth.</param>
/// <param name="Inside">Files stored in the pack itself.</param>
internal sealed record PackResult(int Linked, int Inside);

/// <summary>Saves an installation as .mrpack, the format of Modrinth, which other launchers open too.</summary>
internal static class ModpackExport
{
    private static readonly string[] Private = ["launcher-logs", "logs", "crash-reports", "screenshots", "usercache.json", "usernamecache.json", "debug", "downloads", Installation.PictureName];
    private static readonly string[] Usual = ["mods", "config", "defaultconfigs", "resourcepacks", "shaderpacks", "kubejs", "scripts"];

    public sealed record Part(string Name, bool Usual)
    {
        public string Text => Name switch
        {
            "mods" => "Mods", "config" => "Configurações dos mods (config)", "resourcepacks" => "Texturas", "shaderpacks" => "Shaders",
            "options.txt" => "Suas opções e teclas (options.txt)", "servers.dat" => "Sua lista de servidores (servers.dat)", "saves" => "Seus mundos (saves)", _ => Name
        };
    }

    /// <summary>What can go in the pack. Personal files are offered, but only the usual ones start chosen.</summary>
    internal static IReadOnlyList<Part> Parts(Installation item) => !Directory.Exists(item.Directory) ? [] :
        [.. Directory.EnumerateFileSystemEntries(item.Directory).Where(x => File.Exists(x) || Directory.EnumerateFiles(x, "*", SearchOption.AllDirectories).Any())
            .Select(Path.GetFileName).Where(x => !x!.StartsWith('.') && !Private.Contains(x, StringComparer.OrdinalIgnoreCase))
            .Select(x => new Part(x!, Usual.Contains(x))).OrderByDescending(x => x.Usual).ThenBy(x => Array.IndexOf(Usual, x.Name)).ThenBy(x => x.Name)];

    internal static async Task<PackResult> SaveAsync(Installation item, PackDetails details, IEnumerable<string> parts, string destination,
        ContentService content, IProgress<JobProgress> progress, CancellationToken token)
    {
        if (item.IsHorizon || item.Loader == Loader.OptiFine) throw new InvalidOperationException("Este tipo de instalação não pode virar um modpack do Modrinth.");
        progress.Report(new("Procurando os arquivos no Modrinth..."));
        var chosen = parts.ToHashSet(StringComparer.OrdinalIgnoreCase);
        var items = InstallationFiles.Content(item).Where(x => x.Enabled && chosen.Contains(InstallationFiles.FolderOf(x.Kind))).ToArray();
        await content.DescribeAsync(items, token);
        var linked = items.Where(x => x.Known != null).ToDictionary(x => x.Path, x => x.Known!, StringComparer.OrdinalIgnoreCase);

        var index = Index(item, details, linked.Select(x => (Relative(item, x.Key), x.Value)));
        string temporary = destination + ".tmp";
        int inside = 0;
        try
        {
            await Task.Run(() =>
            {
                using var zip = ZipFile.Open(temporary, ZipArchiveMode.Create);
                using (var writer = new StreamWriter(zip.CreateEntry("modrinth.index.json").Open())) writer.Write(index.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
                var files = chosen.Select(x => AppPaths.ResolveInside(item.Directory, x))
                    .SelectMany(x => Directory.Exists(x) ? Directory.EnumerateFiles(x, "*", SearchOption.AllDirectories) : File.Exists(x) ? [x] : [])
                    .Where(x => !linked.ContainsKey(x) && !x.EndsWith(ContentItem.Off, StringComparison.OrdinalIgnoreCase) && Path.GetFileName(x) != "session.lock").ToArray();
                foreach (string file in files)
                {
                    token.ThrowIfCancellationRequested();
                    zip.CreateEntryFromFile(file, "overrides/" + Relative(item, file));
                    inside++;
                    if (inside % 10 == 0) progress.Report(new($"Guardando o modpack: {inside} de {files.Length} arquivos", inside * 100.0 / files.Length));
                }
            }, token);
            File.Move(temporary, destination, true);
        }
        finally { if (File.Exists(temporary)) File.Delete(temporary); }
        return new(linked.Count, inside);
    }

    private static string Relative(Installation item, string path) => Path.GetRelativePath(item.Directory, path).Replace('\\', '/');

    internal static JsonObject Index(Installation item, PackDetails details, IEnumerable<(string Path, ModrinthFile File)> files)
    {
        var needs = new JsonObject { ["minecraft"] = item.Minecraft };
        if (item.Loader != Loader.Vanilla)
            needs[item.Loader switch { Loader.Fabric => "fabric-loader", Loader.Quilt => "quilt-loader", Loader.NeoForge => "neoforge", _ => "forge" }] =
                ProfileName.Edition(item.Profile, item.Minecraft) ?? throw new InvalidOperationException($"Não foi possível descobrir a versão do {item.Loader} desta instalação.");
        // The format only takes these three words, and what is in the pack must reach the player.
        static string Side(string side) => side is "required" or "optional" ? side : "optional";
        return new JsonObject
        {
            ["formatVersion"] = 1, ["game"] = "minecraft", ["versionId"] = details.Version, ["name"] = details.Name, ["summary"] = details.Summary,
            ["files"] = new JsonArray([.. files.OrderBy(x => x.Path, StringComparer.Ordinal).Select(x => (JsonNode)new JsonObject
            {
                ["path"] = x.Path,
                ["hashes"] = new JsonObject { ["sha1"] = x.File.Sha1, ["sha512"] = x.File.Sha512 },
                ["env"] = new JsonObject { ["client"] = Side(x.File.ClientSide), ["server"] = x.File.ServerSide == "unsupported" ? "unsupported" : Side(x.File.ServerSide) },
                ["downloads"] = new JsonArray(x.File.Url),
                ["fileSize"] = x.File.Size
            })]),
            ["dependencies"] = needs
        };
    }
}
