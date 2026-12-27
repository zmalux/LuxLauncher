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
        Horizon = HorizonService.Find();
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
    internal ModrinthSource Modrinth { get; } = new();
    internal CurseForgeSource? CurseForge { get; }
    internal DiscordService Discord { get; }
    internal IReadOnlyList<Installation> Horizon { get; private set; }

    internal IEnumerable<Installation> All => Installations.Recent.Concat(Horizon);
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

    internal Task<bool> CreateAsync(string name, GameVersion version, Loader loader, OptifineRelease? optifine, string? optifineFile = null) => RunJobAsync(async (progress, token) =>
    {
        string profile = version.Id;
        if (loader == Loader.OptiFine) profile = await OptifineService.InstallAsync(optifine ?? throw new InvalidOperationException("Escolha uma edição do OptiFine."), optifineFile, Game, progress, token);
        else if (loader != Loader.Vanilla) profile = await Loaders.InstallAsync(loader, version.Id, null, Game, progress, token);
        Select(Installations.Add(name, profile, version.Id, loader, version.Type));
        Notify(new($"{name} está pronta para jogar."));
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
        string program = item.Program!;
        try
        {
            if (!(await HorizonService.CheckAsync(program, CancellationToken.None)).Ready)
            {
                Notify(new("Falta preparar o Horizon: entre com a conta que tem o Minecraft Java e baixe o jogo na janela dele.", false, "Abrir o Horizon", () => HorizonService.OpenWindow(program)));
                return;
            }
            Begin(item);
            await HorizonService.PlayAsync(program, CancellationToken.None);
        }
        catch (Exception ex) when (ex is not OutOfMemoryException) { Notify(new(Explain(ex), true, "Abrir o Horizon", () => HorizonService.OpenWindow(program))); }
        finally { if (Running != null) End(); }
    }

    internal Task<bool> InstallHorizonAsync() => RunJobAsync(async (progress, token) =>
    {
        await HorizonService.InstallAsync(progress, token);
        RefreshHorizon();
        if (Horizon.FirstOrDefault() is { } item) Select(item);
        Notify(new("Horizon instalado. Na janela dele, entre com a conta que tem o Minecraft Java."));
        if (Horizon.FirstOrDefault()?.Program is { } program) HorizonService.OpenWindow(program);
    });

    internal void RefreshHorizon()
    {
        Horizon = HorizonService.Find();
        RaiseChanged();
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
        Discord.ShowMenu();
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
