using System.IO;
using System.IO.Compression;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace LuxLauncher.Core;

public sealed record OptifineRelease(string FileName, string Minecraft, string Edition, bool Preview)
{
    public string Profile => Minecraft + "-OptiFine_" + Edition;
    public override string ToString() => Edition.Replace('_', ' ') + (Preview ? " (prévia)" : "");
}

/// <summary>Runs the official OptiFine installer. Nothing from OptiFine is distributed with the launcher.</summary>
internal static class OptifineService
{
    internal static OptifineRelease ParseFileName(string name)
    {
        var match = Regex.Match(name, @"\A(?<preview>preview_)?OptiFine_(?<mc>\d+\.\d+(?:\.\d+)?)_(?<edition>HD_U_[A-Za-z0-9_]+)\.jar\z");
        if (!match.Success) throw new InvalidDataException("Use um arquivo OptiFine original, sem renomear, como OptiFine_1.20.1_HD_U_I6.jar.");
        return new(name, match.Groups["mc"].Value, match.Groups["edition"].Value, match.Groups["preview"].Success);
    }

    internal static OptifineRelease[] ParseCatalog(string page) =>
        Regex.Matches(page, @"(?:preview_)?OptiFine_\d+\.\d+(?:\.\d+)?_HD_U_[A-Za-z0-9_]+\.jar").Select(x => x.Value).Distinct().Select(ParseFileName).ToArray();

    internal static async Task<OptifineRelease[]> GetCatalogAsync(CancellationToken token)
    {
        var releases = ParseCatalog(await Http.Client.GetStringAsync("https://optifine.net/downloads", token));
        return releases.Length > 0 ? releases : throw new InvalidDataException("O site do OptiFine não retornou versões.");
    }

    private static async Task DownloadAsync(OptifineRelease release, string destination, CancellationToken token)
    {
        string page = await Http.Client.GetStringAsync("https://optifine.net/adloadx?f=" + Uri.EscapeDataString(release.FileName), token);
        var link = Regex.Match(page, "href=['\"](?<url>downloadx?\\?[^'\"]+)['\"]");
        if (!link.Success) throw new IOException("O download do OptiFine está indisponível no site oficial.");
        await Http.DownloadAsync(new Uri(new Uri("https://optifine.net/"), WebUtility.HtmlDecode(link.Groups["url"].Value)).ToString(), destination, token);
    }

    internal static void Validate(string installer, string minecraft)
    {
        if (ParseFileName(Path.GetFileName(installer)).Minecraft != minecraft)
            throw new InvalidDataException("O OptiFine não corresponde à versão " + minecraft + ".");
        using var zip = ZipFile.OpenRead(installer);
        if (zip.GetEntry("optifine/Installer.class") == null) throw new InvalidDataException("O arquivo não contém o instalador do OptiFine.");
    }

    /// <summary>Installs from the official site, or from a file the player already has.</summary>
    internal static async Task<string> InstallAsync(OptifineRelease release, string? localFile, GameService game,
        IProgress<JobProgress> progress, CancellationToken token)
    {
        string final = Path.Combine(AppPaths.Versions, release.Profile);
        if (File.Exists(Path.Combine(final, release.Profile + ".json"))) return release.Profile;
        string staging = AppPaths.NewStaging();
        try
        {
            string installer = Path.Combine(staging, release.FileName);
            progress.Report(new("Baixando OptiFine do site oficial..."));
            if (localFile == null) await DownloadAsync(release, installer, token); else File.Copy(localFile, installer);
            Validate(installer, release.Minecraft);
            await game.InstallAsync(release.Minecraft, progress, token);
            string java = await game.GetJavaAsync(release.Minecraft, token);

            progress.Report(new("Instalando OptiFine..."));
            string vanilla = Path.Combine(staging, "versions", release.Minecraft);
            Directory.CreateDirectory(vanilla);
            foreach (string extension in new[] { ".jar", ".json" })
                File.Copy(Path.Combine(AppPaths.Versions, release.Minecraft, release.Minecraft + extension), Path.Combine(vanilla, release.Minecraft + extension));
            await File.WriteAllTextAsync(Path.Combine(staging, "launcher_profiles.json"), "{\"profiles\":{}}", token);
            await using (var source = Assembly.GetExecutingAssembly().GetManifestResourceStream("LuxOptifineBridge.class") ?? throw new IOException("Componente do instalador ausente."))
            await using (var target = File.Create(Path.Combine(staging, "LuxOptifineBridge.class"))) await source.CopyToAsync(target, token);

            var (code, _) = await LoaderService.RunJavaAsync(java, staging,
                ["-Djava.awt.headless=true", "-cp", staging + Path.PathSeparator + installer, "LuxOptifineBridge", staging], token);
            if (code != 0) throw new IOException("O instalador do OptiFine não concluiu esta versão. Tente outra edição.");

            string created = Path.Combine(staging, "versions", release.Profile);
            using (var json = JsonDocument.Parse(await File.ReadAllTextAsync(Path.Combine(created, release.Profile + ".json"), token)))
                if (json.RootElement.GetProperty("id").GetString() != release.Profile) throw new InvalidDataException("O instalador gerou um perfil inesperado.");
            CopyLibraries(Path.Combine(staging, "libraries"));
            AppPaths.DeleteQuietly(final);
            Directory.Move(created, final);
            return release.Profile;
        }
        finally { AppPaths.DeleteQuietly(staging); }
    }

    private static void CopyLibraries(string from)
    {
        var files = Directory.GetFiles(from, "*.jar", SearchOption.AllDirectories);
        if (files.Length == 0) throw new InvalidDataException("O instalador não gerou as bibliotecas necessárias.");
        foreach (string file in files)
        {
            using (var zip = ZipFile.OpenRead(file)) if (zip.Entries.Count == 0) throw new InvalidDataException("Biblioteca do OptiFine vazia.");
            string target = Path.Combine(AppPaths.Minecraft, "libraries", Path.GetRelativePath(from, file));
            if (!File.Exists(target))
            {
                Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                File.Copy(file, target);
            }
            else if (!SHA256.HashData(File.ReadAllBytes(target)).SequenceEqual(SHA256.HashData(File.ReadAllBytes(file))))
                throw new IOException("Já existe uma biblioteca diferente desta edição. Escolha outra edição do OptiFine.");
        }
    }
}
