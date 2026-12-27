using System.IO;
using System.IO.Compression;

namespace LuxLauncher.Core;

/// <summary>What the player does with the files of an installation: mods on and off, and world backups.</summary>
internal static class InstallationFiles
{
    private const string Off = ".disabled";

    internal sealed record ModFile(string Path)
    {
        public bool Enabled => !Path.EndsWith(Off, StringComparison.OrdinalIgnoreCase);
        public string Name => System.IO.Path.GetFileNameWithoutExtension(Enabled ? Path : Path[..^Off.Length]);
    }

    internal static IReadOnlyList<ModFile> Mods(Installation item)
    {
        string folder = Path.Combine(item.Directory, "mods");
        return !Directory.Exists(folder) ? [] : Directory.EnumerateFiles(folder)
            .Where(x => x.EndsWith(".jar", StringComparison.OrdinalIgnoreCase) || x.EndsWith(".jar" + Off, StringComparison.OrdinalIgnoreCase))
            .Select(x => new ModFile(x)).OrderBy(x => x.Name, StringComparer.CurrentCultureIgnoreCase).ToArray();
    }

    internal static void Switch(ModFile mod) => File.Move(mod.Path, mod.Enabled ? mod.Path + Off : mod.Path[..^Off.Length]);

    /// <summary>Copies the chosen files, keeping any that is already there. Returns how many were added.</summary>
    internal static int AddMods(Installation item, IEnumerable<string> files)
    {
        string folder = Path.Combine(item.Directory, "mods");
        Directory.CreateDirectory(folder);
        int added = 0;
        foreach (string file in files.Where(x => x.EndsWith(".jar", StringComparison.OrdinalIgnoreCase)))
        {
            string target = Path.Combine(folder, Path.GetFileName(file));
            if (File.Exists(target)) continue;
            File.Copy(file, target);
            added++;
        }
        return added;
    }

    internal static Task BackupWorldsAsync(Installation item, string destination, IProgress<JobProgress> progress, CancellationToken token) => Task.Run(() =>
    {
        string saves = Path.Combine(item.Directory, "saves"), temporary = destination + ".tmp";
        try
        {
            using (var zip = ZipFile.Open(temporary, ZipArchiveMode.Create))
            {
                // session.lock is held by an open world and means nothing in a copy.
                var files = Directory.EnumerateFiles(saves, "*", SearchOption.AllDirectories).Where(x => Path.GetFileName(x) != "session.lock").ToArray();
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
