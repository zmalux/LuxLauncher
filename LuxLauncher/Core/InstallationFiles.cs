using System.IO;
using System.IO.Compression;
using Microsoft.VisualBasic.FileIO;

namespace LuxLauncher.Core;

/// <summary>One mod, texture or shader of an installation, with what Modrinth knows about it.</summary>
public sealed class ContentItem(string path, CatalogKind kind)
{
    internal const string Off = ".disabled";

    public string Path { get; } = path;
    public CatalogKind Kind { get; } = kind;
    public bool Enabled => !Path.EndsWith(Off, StringComparison.OrdinalIgnoreCase);
    /// <summary>File name without the mark that turns it off.</summary>
    public string FileName => System.IO.Path.GetFileName(Enabled ? Path : Path[..^Off.Length]);

    internal ModrinthFile? Known { get; set; }
    internal ModrinthFile? Update { get; set; }

    public string Title => Known?.Title ?? System.IO.Path.GetFileNameWithoutExtension(FileName);
    public string? IconUrl => Known?.IconUrl;
    public string KindText => Kind switch { CatalogKind.ResourcePack => "Textura", CatalogKind.Shader => "Shader", _ => "Mod" };
    public string Detail => KindText + ", " + (Known?.Version ?? FileName);
    public string UpdateText => Update == null ? "" : "Atualizar";
    public string UpdateHint => Update == null ? "" : "Nova versão: " + Update.Version;
}

/// <summary>What the player does with the files of an installation: content on and off, worlds, pictures and logs.</summary>
internal static class InstallationFiles
{
    internal static string FolderOf(CatalogKind kind) => kind switch
    {
        CatalogKind.ResourcePack => "resourcepacks", CatalogKind.Shader => "shaderpacks", CatalogKind.World => "saves", _ => "mods"
    };

    internal static IReadOnlyList<ContentItem> Content(Installation item) =>
        [.. Scan(item, CatalogKind.Mod, ".jar"), .. Scan(item, CatalogKind.ResourcePack, ".zip"), .. Scan(item, CatalogKind.Shader, ".zip")];

    private static IEnumerable<ContentItem> Scan(Installation item, CatalogKind kind, string extension)
    {
        string folder = Path.Combine(item.Directory, FolderOf(kind));
        return !Directory.Exists(folder) ? [] : Directory.EnumerateFiles(folder).Select(x => new ContentItem(x, kind))
            .Where(x => x.FileName.EndsWith(extension, StringComparison.OrdinalIgnoreCase)).OrderBy(x => x.FileName, StringComparer.CurrentCultureIgnoreCase);
    }

    internal static void Switch(ContentItem content) => File.Move(content.Path, content.Enabled ? content.Path + ContentItem.Off : content.Path[..^ContentItem.Off.Length]);

    internal static void Recycle(string path)
    {
        if (Directory.Exists(path)) FileSystem.DeleteDirectory(path, UIOption.OnlyErrorDialogs, RecycleOption.SendToRecycleBin);
        else if (File.Exists(path)) FileSystem.DeleteFile(path, UIOption.OnlyErrorDialogs, RecycleOption.SendToRecycleBin);
    }

    /// <summary>Copies each file to the folder it belongs in, keeping any that is already there. Returns how many were added.</summary>
    internal static int Add(Installation item, IEnumerable<string> files)
    {
        int added = 0;
        foreach (string file in files)
        {
            if (Recognise(file) is not { } kind || kind == CatalogKind.Mod && !item.RunsMods) continue;
            string target = Path.Combine(item.Directory, FolderOf(kind), Path.GetFileName(file));
            if (File.Exists(target) || File.Exists(target + ContentItem.Off)) continue;
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            File.Copy(file, target);
            added++;
        }
        return added;
    }

    internal static CatalogKind? Recognise(string file)
    {
        if (file.EndsWith(".jar", StringComparison.OrdinalIgnoreCase)) return CatalogKind.Mod;
        if (!file.EndsWith(".zip", StringComparison.OrdinalIgnoreCase)) return null;
        try
        {
            using var zip = ZipFile.OpenRead(file);
            // A shader pack may sit inside a folder of its own.
            if (zip.Entries.Any(x => x.FullName.StartsWith("shaders/") || x.FullName.Split('/') is [_, "shaders", _, ..])) return CatalogKind.Shader;
            return zip.GetEntry("pack.mcmeta") != null ? CatalogKind.ResourcePack : null;
        }
        catch (InvalidDataException) { return null; }
    }

    public sealed record World(string Path, string Name, string? Picture, DateTime Changed)
    {
        public string Detail => "Aberto em " + Changed.ToString("dd/MM/yyyy HH:mm");
    }

    internal static IReadOnlyList<World> Worlds(Installation item)
    {
        string saves = Path.Combine(item.Directory, "saves");
        return !Directory.Exists(saves) ? [] : [.. Directory.EnumerateDirectories(saves).Select(x =>
        {
            string level = Path.Combine(x, "level.dat"), picture = Path.Combine(x, "icon.png");
            return new World(x, Path.GetFileName(x), File.Exists(picture) ? picture : null, File.Exists(level) ? File.GetLastWriteTime(level) : Directory.GetLastWriteTime(x));
        }).OrderByDescending(x => x.Changed)];
    }

    internal static IReadOnlyList<string> Pictures(Installation item) => Newest(item, "screenshots", "*.png");

    public sealed record Log(string Path)
    {
        public string Name => (Path.Contains("crash-reports") ? "Erro: " : "") + System.IO.Path.GetFileNameWithoutExtension(Path);
    }

    internal static IReadOnlyList<Log> Logs(Installation item) =>
        [.. Newest(item, "launcher-logs", "*.log").Concat(Newest(item, "crash-reports", "*.txt")).OrderByDescending(File.GetLastWriteTimeUtc).Select(x => new Log(x))];

    private static IReadOnlyList<string> Newest(Installation item, string name, string pattern)
    {
        string folder = Path.Combine(item.Directory, name);
        return !Directory.Exists(folder) ? [] : [.. Directory.EnumerateFiles(folder, pattern).OrderByDescending(File.GetLastWriteTimeUtc)];
    }

    /// <summary>The end of a log, which is where a failure shows. The game may still be writing to it.</summary>
    internal static async Task<string> ReadEndAsync(string path, int bytes = 400_000)
    {
        await using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        bool cut = file.Length > bytes;
        if (cut) file.Seek(-bytes, SeekOrigin.End);
        using var reader = new StreamReader(file);
        if (cut) await reader.ReadLineAsync();
        return GameRun.Redact(await reader.ReadToEndAsync());
    }

    /// <summary>Saves the worlds as ZIP: all of them, or only the one given.</summary>
    internal static Task BackupWorldsAsync(Installation item, string? world, string destination, IProgress<JobProgress> progress, CancellationToken token) => Task.Run(() =>
    {
        string saves = Path.Combine(item.Directory, "saves"), temporary = destination + ".tmp";
        try
        {
            using (var zip = ZipFile.Open(temporary, ZipArchiveMode.Create))
            {
                // session.lock is held by an open world and means nothing in a copy.
                var files = Directory.EnumerateFiles(world ?? saves, "*", System.IO.SearchOption.AllDirectories).Where(x => Path.GetFileName(x) != "session.lock").ToArray();
                for (int i = 0; i < files.Length; i++)
                {
                    token.ThrowIfCancellationRequested();
                    zip.CreateEntryFromFile(files[i], Path.GetRelativePath(saves, files[i]).Replace('\\', '/'));
                    if (i % 10 == 0) progress.Report(new("Guardando os mundos de " + item.Name, i * 100.0 / files.Length));
                }
            }
            File.Move(temporary, destination, true);
        }
        finally { if (File.Exists(temporary)) File.Delete(temporary); }
    }, token);
}
