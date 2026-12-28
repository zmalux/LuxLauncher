using System.Collections.Concurrent;
using System.Diagnostics;
using System.IO;
using System.Text.RegularExpressions;
using CmlLib.Core;
using CmlLib.Core.Auth;
using CmlLib.Core.Installers;
using CmlLib.Core.ProcessBuilder;

namespace LuxLauncher.Core;

/// <summary>Downloads the game from Mojang and starts it with the right Java.</summary>
internal sealed class GameService
{
    private static MinecraftLauncher CreateLauncher(string? gameDirectory = null)
    {
        var shared = new MinecraftPath(AppPaths.Minecraft);
        if (gameDirectory == null) return new(shared);
        // The game files are shared; saves, mods and options belong to the installation.
        return new(new MinecraftPath(gameDirectory)
        {
            Library = shared.Library, Versions = shared.Versions, Assets = shared.Assets, Runtime = shared.Runtime
        });
    }

    internal Task InstallAsync(string profile, IProgress<JobProgress> progress, CancellationToken token) =>
        InstallAsync(CreateLauncher(), profile, progress, token);

    private static async Task InstallAsync(MinecraftLauncher launcher, string profile, IProgress<JobProgress> progress, CancellationToken token)
    {
        string text = "Verificando os arquivos do Minecraft...";
        progress.Report(new(text));
        long reported = 0;
        var files = new SyncProgress<InstallerProgressChangedEventArgs>(x => text = $"Baixando Minecraft: {x.ProgressedTasks} de {x.TotalTasks} arquivos");
        var bytes = new SyncProgress<ByteProgress>(x =>
        {
            long now = Environment.TickCount64;
            if (now - Interlocked.Read(ref reported) < 80) return;
            Interlocked.Exchange(ref reported, now);
            progress.Report(new(text, x.TotalBytes > 0 ? Math.Clamp(x.ToRatio() * 100, 0, 100) : null));
        });
        await Task.Run(async () => await launcher.InstallAsync(profile, files, bytes, token), token);
    }

    internal async Task<string> GetJavaAsync(string profile, CancellationToken token)
    {
        var launcher = CreateLauncher();
        var version = await launcher.GetVersionAsync(profile, token);
        string? java = launcher.GetJavaPath(version) ?? launcher.GetDefaultJavaPath();
        return java != null && File.Exists(java) ? java : throw new FileNotFoundException("O Java desta versão não foi encontrado.");
    }

    internal async Task<GameRun> StartAsync(Installation item, MSession session, LauncherSettings settings,
        IProgress<JobProgress> progress, CancellationToken token, bool demo = false)
    {
        Directory.CreateDirectory(item.Directory);
        var launcher = CreateLauncher(item.Directory);
        await InstallAsync(launcher, item.Profile, progress, token);
        progress.Report(new("Abrindo o jogo..."));
        var process = await launcher.BuildProcessAsync(item.Profile, Options(item, session, settings, demo), token);
        process.StartInfo.WorkingDirectory = item.Directory;
        return GameRun.Start(process, Path.Combine(item.Directory, "launcher-logs"));
    }

    /// <summary>The game opens complete. Only the tests, which have no account, ask for the demo.</summary>
    internal static MLaunchOption Options(Installation item, MSession session, LauncherSettings settings, bool demo = false)
    {
        int memory = Math.Clamp(item.MaximumRamMb ?? settings.MaximumRamMb, 1024, Math.Max(1024, SystemMemory.TotalMb));
        string java = item.JvmArguments ?? settings.JvmArguments;
        var option = new MLaunchOption
        {
            Session = session,
            IsDemo = demo,
            MaximumRamMb = memory,
            MinimumRamMb = Math.Min(512, memory),
            ScreenWidth = settings.ScreenWidth,
            ScreenHeight = settings.ScreenHeight,
            FullScreen = settings.FullScreen,
            GameLauncherName = AppInfo.Name,
            GameLauncherVersion = AppInfo.Version,
            VersionType = AppInfo.Name
        };
        if (!string.IsNullOrWhiteSpace(java))
            option.ExtraJvmArguments = [.. MLaunchOption.DefaultExtraJvmArguments, MArgument.FromCommandLine(java)];
        return option;
    }

    private sealed class SyncProgress<T>(Action<T> report) : IProgress<T>
    {
        public void Report(T value) => report(value);
    }
}

/// <summary>One running game: its log without session tokens, and how it ended.</summary>
internal sealed class GameRun
{
    private readonly ConcurrentQueue<string> tail = new();
    private readonly DateTimeOffset started = DateTimeOffset.Now;

    internal Process Process { get; }
    internal string LogPath { get; }
    internal Task<(int Code, TimeSpan Played)> Finished { get; }
    internal string Tail => string.Join('\n', tail);

    private GameRun(Process process, string logPath)
    {
        Process = process;
        LogPath = logPath;
        Finished = WatchAsync();
    }

    /// <param name="input">Text for the game's standard input, such as the account of the Rust version.</param>
    internal static GameRun Start(Process process, string logFolder, string? input = null)
    {
        process.StartInfo.UseShellExecute = false;
        process.StartInfo.CreateNoWindow = true;
        process.StartInfo.RedirectStandardOutput = process.StartInfo.RedirectStandardError = true;
        process.StartInfo.RedirectStandardInput = input != null;
        if (input != null) process.StartInfo.StandardInputEncoding = new System.Text.UTF8Encoding(false);
        Directory.CreateDirectory(logFolder);
        foreach (var old in new DirectoryInfo(logFolder).GetFiles("*.log").OrderByDescending(x => x.LastWriteTimeUtc).Skip(9))
            try { old.Delete(); } catch (IOException) { }
        if (!process.Start()) throw new IOException("O jogo não abriu.");
        // A game that closed already has nothing to read; its exit code tells why.
        if (input != null) try { process.StandardInput.Write(input); process.StandardInput.Close(); } catch (IOException) { }
        return new(process, Path.Combine(logFolder, DateTime.Now.ToString("yyyy-MM-dd-HHmmss") + ".log"));
    }

    private async Task<(int, TimeSpan)> WatchAsync()
    {
        await Task.WhenAll(CopyLogAsync(Process.StandardOutput, LogPath), CopyLogAsync(Process.StandardError, LogPath + ".err"));
        await Process.WaitForExitAsync();
        string errors = LogPath + ".err";
        if (File.Exists(errors))
        {
            try
            {
                if (new FileInfo(errors).Length > 0) await File.AppendAllTextAsync(LogPath, "\n--- stderr ---\n" + await File.ReadAllTextAsync(errors));
                File.Delete(errors);
            }
            catch (IOException) { }
        }
        return (Process.ExitCode, DateTimeOffset.Now - started);
    }

    /// <summary>Always drains the game's output, even when the log can't be written: a full pipe would freeze the game.</summary>
    internal async Task CopyLogAsync(StreamReader reader, string path) => await CopyLogAsync(reader, path, line =>
    {
        tail.Enqueue(line);
        while (tail.Count > 30) tail.TryDequeue(out _);
    });

    internal static async Task CopyLogAsync(StreamReader reader, string path, Action<string> seen)
    {
        StreamWriter? writer = null;
        try { writer = new StreamWriter(path) { AutoFlush = true }; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
        while (await reader.ReadLineAsync() is { } line)
        {
            line = Redact(line);
            seen(line);
            if (writer == null) continue;
            try { await writer.WriteLineAsync(line); }
            catch (IOException) { writer = null; }
        }
        if (writer != null) try { await writer.DisposeAsync(); } catch (IOException) { }
    }

    internal static string Redact(string line)
    {
        line = Regex.Replace(line, @"(?i)(--accessToken[\s,]+|access_?token[""'\s:=]+|Authorization:\s*Bearer\s+|session\sID\sis\s+|\(Session\sID\sis\s+)[^\s"",)]+", "$1[token removido]");
        return Regex.Replace(line, @"eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]*", "[token removido]");
    }
}
