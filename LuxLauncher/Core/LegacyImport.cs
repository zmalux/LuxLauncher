using System.IO;

namespace LuxLauncher.Core;

/// <summary>Brings worlds, mods and accounts from KoshLauncher. It only copies: the old folder stays as it was.</summary>
internal static class LegacyImport
{
    internal static bool IsAvailable => Directory.Exists(Path.Combine(AppPaths.LegacyRoot, "Minecraft", "versions"))
        || Directory.Exists(Path.Combine(AppPaths.LegacyRoot, "Instances"));

    internal static Task<int> RunAsync(InstallationStore store, IProgress<JobProgress> progress, CancellationToken token) => Task.Run(() =>
    {
        var files = new List<string>();
        foreach (string folder in new[] { "Minecraft", "Instances" })
        {
            string path = Path.Combine(AppPaths.LegacyRoot, folder);
            if (Directory.Exists(path)) files.AddRange(Directory.EnumerateFiles(path, "*", SearchOption.AllDirectories));
        }
        string accounts = Path.Combine(AppPaths.LegacyRoot, "accounts.protected");
        if (File.Exists(accounts)) files.Add(accounts);

        for (int i = 0; i < files.Count; i++)
        {
            token.ThrowIfCancellationRequested();
            string target = Path.Combine(AppPaths.Root, Path.GetRelativePath(AppPaths.LegacyRoot, files[i]));
            if (!File.Exists(target))
            {
                Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                string temporary = target + ".import";
                File.Copy(files[i], temporary, true);
                File.Move(temporary, target);
            }
            if (i % 20 == 0) progress.Report(new("Copiando seus dados do KoshLauncher...", i * 100.0 / files.Count));
        }

        int adopted = 0;
        if (Directory.Exists(AppPaths.Versions))
            foreach (string directory in Directory.EnumerateDirectories(AppPaths.Versions))
            {
                string profile = Path.GetFileName(directory);
                // Only profiles that were played have an instance folder with the player's things.
                if (File.Exists(Path.Combine(directory, profile + ".json")) &&
                    Directory.Exists(Path.Combine(AppPaths.LegacyRoot, "Instances", profile)) && store.Adopt(profile, profile)) adopted++;
            }
        return adopted;
    }, token);
}
