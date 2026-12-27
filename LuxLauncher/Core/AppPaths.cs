using System.IO;

namespace LuxLauncher.Core;

internal static class AppPaths
{
    private static string Local => Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);

    /// <summary>LUXLAUNCHER_DATA moves every file of the launcher, which also keeps the tests off real data.</summary>
    internal static string Root { get; } =
        Environment.GetEnvironmentVariable("LUXLAUNCHER_DATA") is { Length: > 0 } custom
            ? Path.GetFullPath(custom)
            : Path.Combine(Local, "LuxLauncher");

    internal static string LegacyRoot { get; } =
        Environment.GetEnvironmentVariable("LUXLAUNCHER_LEGACY_DATA") is { Length: > 0 } custom
            ? Path.GetFullPath(custom)
            : Path.Combine(Local, "KoshLauncher");

    internal static string Minecraft => Path.Combine(Root, "Minecraft");
    internal static string Versions => Path.Combine(Minecraft, "versions");
    internal static string Instances => Path.Combine(Root, "Instances");
    internal static string Cache => Path.Combine(Root, "Cache");
    internal static string Settings => Path.Combine(Root, "settings.json");
    internal static string Installations => Path.Combine(Root, "installations.json");
    internal static string Accounts => Path.Combine(Root, "accounts.protected");
    internal static string WebView => Path.Combine(Root, "WebView2");

    internal static string NewStaging()
    {
        string path = Path.Combine(Root, "Staging", Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(path);
        return path;
    }

    internal static void DeleteQuietly(string path)
    {
        try { if (Directory.Exists(path)) Directory.Delete(path, true); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
    }

    /// <summary>Resolves an archive entry inside a folder, refusing names that escape it.</summary>
    internal static string ResolveInside(string folder, string relative)
    {
        string root = Path.GetFullPath(folder) + Path.DirectorySeparatorChar;
        string target = Path.GetFullPath(Path.Combine(folder, relative.Replace('/', Path.DirectorySeparatorChar)));
        if (!target.StartsWith(root, StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("O arquivo contém um caminho inseguro.");
        return target;
    }

    internal static void WriteAtomically(string path, string text)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        string temporary = path + ".tmp";
        File.WriteAllText(temporary, text);
        File.Move(temporary, path, true);
    }
}
