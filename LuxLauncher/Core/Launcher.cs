using System.Diagnostics;
using System.IO;
using System.Windows.Threading;
using CmlLib.Core.Auth;

namespace LuxLauncher.Core;

internal sealed record Notice(string Text, bool IsError = false, string? ActionText = null, Action? Action = null);

/// <summary>What the pages share: the player's data, the services and the one job running at a time.</summary>
internal sealed class Launcher : IDisposable
{
    private readonly Dispatcher dispatcher = Dispatcher.CurrentDispatcher;
    private CancellationTokenSource? cancel;

    internal Launcher()
    {
        Directory.CreateDirectory(AppPaths.Root);
        AppPaths.DeleteQuietly(Path.Combine(AppPaths.Root, "Staging"));
        Settings = LauncherSettings.Load();
        Accounts = new(Settings);
        Discord = new(Settings);
        Modpacks = new(Game, Loaders, Installations);
        CurseForge = CurseForgeSource.FromEnvironment();
        Rust = new(Game);
        Installations.Changed += RaiseChanged;
        Accounts.Changed += RaiseChanged;
        Discord.Changed += RaiseChanged;
    }

    internal LauncherSettings Settings { get; }
    internal AccountService Accounts { get; }
    internal InstallationStore Installations { get; } = new();
    internal VersionCatalog Versions { get; } = new();
    internal LoaderService Loaders { get; } = new();
    internal GameService Game { get; } = new();
    internal ModpackService Modpacks { get; }
    internal ContentService Content { get; } = new();
    internal ModrinthSource Modrinth { get; } = new();
    internal CurseForgeSource? CurseForge { get; }
    internal DiscordService Discord { get; }
    internal HorizonService Rust { get; }
    internal UpdateService Updates { get; } = new();

    internal IEnumerable<Installation> All => Installations.Recent.Concat(HorizonService.Installations);
    internal Installation? Selected => All.FirstOrDefault(x => x.Id == Settings.InstallationId) ?? All.FirstOrDefault();

    internal bool IsBusy => cancel != null;
    internal JobProgress Job { get; private set; }
    internal Installation? Running { get; private set; }
    /// <summary>Opens the game as its demo. Used by the tests, which have no account.</summary>
    internal bool Demo { get; init; }

    /// <summary>Data, account or activity changed. Always raised on the window's thread.</summary>
    internal event Action? Changed;
    internal event Action? JobChanged;
    internal event Action<Notice>? Noticed;
    internal event Action? GameStarted;
    internal event Action? GameEnded;

    internal void RaiseChanged()
    {
        if (dispatcher.CheckAccess()) Changed?.Invoke(); else dispatcher.InvokeAsync(() => Changed?.Invoke());
    }

    internal void Notify(Notice notice) => Noticed?.Invoke(notice);

    internal void Select(Installation item)
    {
        Settings.InstallationId = item.Id;
        Settings.Save();
        RaiseChanged();
    }

    /// <summary>Loads the game list. Without internet the installations that exist keep working.</summary>
    internal async Task RefreshVersionsAsync()
    {
        try { Installations.FollowLatest((await Versions.GetAsync()).LatestRelease); }
        catch (Exception ex) when (ex is not OutOfMemoryException) { Notify(new("Sem conexão com a Mojang. As versões já instaladas continuam funcionando.", true)); }
    }

    internal void CancelJob() => cancel?.Cancel();

    /// <summary>Runs one download or installation, with progress in the bar and errors as a notice.</summary>
    internal async Task<bool> RunJobAsync(Func<IProgress<JobProgress>, CancellationToken, Task> work)
    {
        if (IsBusy) { Notify(new("Espere a tarefa atual terminar, ou cancele na barra de baixo.")); return false; }
        cancel = new CancellationTokenSource();
        Report(new("Preparando..."));
        RaiseChanged();
        try
        {
            await work(new Progress<JobProgress>(x => { if (IsBusy) Report(x); }), cancel.Token);
            return true;
        }
        catch (OperationCanceledException) when (cancel.IsCancellationRequested) { Notify(new("Tarefa cancelada.")); }
        catch (Exception ex) when (ex is not OutOfMemoryException) { Notify(new(Explain(ex), true)); }
        finally
        {
            cancel.Dispose();
            cancel = null;
            JobChanged?.Invoke();
            RaiseChanged();
        }
        return false;
    }

    private void Report(JobProgress progress)
    {
        Job = progress;
        JobChanged?.Invoke();
    }

    internal static string Explain(Exception ex) => ex switch
    {
        System.Net.Http.HttpRequestException { StatusCode: { } code } => $"O servidor respondeu com erro {(int)code}. Tente de novo daqui a pouco.",
        System.Net.Http.HttpRequestException or OperationCanceledException => "A conexão falhou. Confira sua internet e tente de novo.",
        UnauthorizedAccessException => "O Windows não deixou gravar em um arquivo. " + ex.Message,
        _ => ex.Message
    };

    private async Task<string> PrepareAsync(GameVersion version, Loader loader, OptifineRelease? optifine, string? optifineFile, IProgress<JobProgress> progress, CancellationToken token) => loader switch
    {
        Loader.Vanilla => version.Id,
        Loader.OptiFine => await OptifineService.InstallAsync(optifine ?? throw new InvalidOperationException("Escolha uma edição do OptiFine."), optifineFile, Game, progress, token),
        _ => await Loaders.InstallAsync(loader, version.Id, null, Game, progress, token)
    };

    /// <summary>Creates an installation. Null when it failed or was cancelled.</summary>
    internal async Task<Installation?> CreateAsync(string name, GameVersion version, Loader loader, OptifineRelease? optifine, string? optifineFile = null)
    {
        Installation? made = null;
        await RunJobAsync(async (progress, token) =>
        {
            string profile = await PrepareAsync(version, loader, optifine, optifineFile, progress, token);
            Select(made = Installations.Add(name, profile, version.Id, loader, version.Type));
            Notify(new($"{name} está pronta para jogar."));
        });
        return made;
    }

    /// <summary>Moves an installation to another game version or loader. Worlds and mods stay where they are.</summary>
    internal Task<bool> ChangeVersionAsync(Installation item, GameVersion version, Loader loader, OptifineRelease? optifine) => RunJobAsync(async (progress, token) =>
    {
        string profile = await PrepareAsync(version, loader, optifine, null, progress, token);
        (item.Profile, item.Minecraft, item.Loader, item.Channel, item.FollowsLatest) = (profile, version.Id, loader, version.Type, false);
        Installations.Save();
        Notify(new($"{item.Name} agora usa {(loader == Loader.Vanilla ? "Minecraft" : loader)} {version.Id}." + (item.ModCount > 0 ? " Atualize os mods em Conteúdo." : "")));
    });

    internal Task<bool> DuplicateAsync(Installation item) => RunJobAsync(async (progress, token) =>
    {
        string staging = AppPaths.NewStaging();
        try
        {
            string[] files = Directory.Exists(item.Directory) ? Directory.GetFiles(item.Directory, "*", SearchOption.AllDirectories) : [];
            await Task.Run(() =>
            {
                for (int i = 0; i < files.Length; i++)
                {
                    token.ThrowIfCancellationRequested();
                    if (Path.GetFileName(files[i]) == "session.lock") continue;
                    string target = Path.Combine(staging, Path.GetRelativePath(item.Directory, files[i]));
                    Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                    File.Copy(files[i], target);
                    if (i % 10 == 0) progress.Report(new("Copiando " + item.Name, i * 100.0 / files.Length));
                }
            }, token);
            var copy = Installations.Add(item.Name + " (cópia)", item.Profile, item.Minecraft, item.Loader, item.Channel);
            (copy.MaximumRamMb, copy.JvmArguments) = (item.MaximumRamMb, item.JvmArguments);
            Directory.Delete(copy.Directory);
            Directory.Move(staging, copy.Directory);
            Installations.Save();
            Notify(new($"{copy.Name} está em Instalações."));
        }
        finally { AppPaths.DeleteQuietly(staging); }
    });

    internal async Task PlayAsync(Installation item)
    {
        if (Running != null) { Notify(new("Já existe um jogo aberto.")); return; }
        Select(item);
        if (item.IsHorizon) { await PlayHorizonAsync(item); return; }
        if (Accounts.Current == null && !AccountService.IsValidNickname(Settings.Nickname)) { Notify(new("Escolha um nick de 3 a 16 letras, números ou _ para jogar offline.", true)); return; }

        GameRun? run = null;
        await RunJobAsync(async (progress, token) =>
        {
            MSession session;
            if (Settings.AccountId != null) progress.Report(new("Renovando sua conta Microsoft..."));
            try { session = await Accounts.RenewAsync(token) ?? MSession.CreateOfflineSession(Settings.Nickname); }
            catch (Exception ex) when (ex is not OperationCanceledException) { throw new InvalidOperationException("Não foi possível usar sua conta. " + AccountService.Explain(ex), ex); }
            run = await Game.StartAsync(item, session, Settings, progress, token, Demo);
        });
        if (run != null) await FollowAsync(item, run);
    }

    private async Task FollowAsync(Installation item, GameRun run)
    {
        item.LastPlayed = DateTimeOffset.Now;
        Begin(item);
        Installations.Save();
        var (code, played) = await run.Finished;
        item.SecondsPlayed += (long)played.TotalSeconds;
        Installations.Save();
        End();
        if (code != 0) Notify(new($"O jogo fechou com o erro {code}. O registro mostra o que aconteceu.", true, "Abrir registro", () => OpenPath(run.LogPath)));
        run.Process.Dispose();
    }

    private async Task PlayHorizonAsync(Installation item)
    {
        if (Accounts.Current == null && !Demo) { Notify(new("As versões em Rust pedem uma conta Microsoft que tenha o Minecraft: Java Edition. Entre com ela no menu da conta.", true)); return; }
        var build = HorizonService.Of(item);
        GameRun? run = null;
        await RunJobAsync(async (progress, token) =>
        {
            var session = await OwnerAsync(build, progress, token);
            if (!await HorizonService.IsReadyAsync(build, token)) await Rust.InstallAsync(build, session?.UUID ?? "", progress, token);
            progress.Report(new("Abrindo o jogo..."));
            run = HorizonService.Start(build, item, session, Settings);
        });
        if (run != null) await FollowAsync(item, run);
    }

    /// <summary>The session of an account that owns the game. Null only in the tests.</summary>
    private async Task<MSession?> OwnerAsync(HorizonBuild build, IProgress<JobProgress> progress, CancellationToken token)
    {
        if (Demo) return null;
        progress.Report(new("Conferindo sua conta Microsoft..."));
        MSession session;
        try { session = await Accounts.RenewAsync(token) ?? throw new InvalidOperationException("Entre com uma conta Microsoft."); }
        catch (Exception ex) when (ex is not OperationCanceledException) { throw new InvalidOperationException("Não foi possível usar sua conta. " + AccountService.Explain(ex), ex); }
        await HorizonService.RequireOwnerAsync(build, session, token);
        return session;
    }

    internal async Task UpdateHorizonAsync(Installation item)
    {
        if (Running == item) { Notify(new("Feche o jogo antes de atualizar.", true)); return; }
        var build = HorizonService.Of(item);
        await RunJobAsync(async (progress, token) =>
        {
            var session = await OwnerAsync(build, progress, token);
            Notify(new(await Rust.InstallAsync(build, session?.UUID ?? "", progress, token) ? $"{item.Name} atualizado." : $"{item.Name} já está na versão mais nova."));
        });
    }

    /// <summary>Looks for a new launcher now and every hour. Without internet it tries again later.</summary>
    internal async Task KeepUpdatedAsync(Action restart)
    {
        while (Updates.IsInstalled)
        {
            try { if (await Updates.DownloadAsync()) Notify(new($"O {AppInfo.Name} {Updates.ReadyVersion} está pronto. Ele entra quando você fechar o launcher.", false, "Atualizar agora", restart)); }
            catch (Exception ex) when (ex is not OutOfMemoryException) { }
            await Task.Delay(TimeSpan.FromHours(1));
        }
    }

    private void Begin(Installation item)
    {
        Running = item;
        Discord.ShowPlaying(item);
        GameStarted?.Invoke();
        RaiseChanged();
    }

    private void End()
    {
        Running = null;
        Discord.ShowNothing();
        GameEnded?.Invoke();
        RaiseChanged();
    }

    /// <summary>Opens a folder, file or web page with the program Windows uses for it.</summary>
    internal void OpenPath(string path)
    {
        try { Process.Start(new ProcessStartInfo(path) { UseShellExecute = true })?.Dispose(); }
        catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or FileNotFoundException) { Notify(new("Não foi possível abrir " + path, true)); }
    }

    public void Dispose() => Discord.Dispose();
}
