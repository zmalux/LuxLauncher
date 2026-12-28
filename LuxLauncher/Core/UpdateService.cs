using Velopack;
using Velopack.Sources;

namespace LuxLauncher.Core;

/// <summary>
/// Keeps the installed launcher on the newest version published on GitHub. It downloads in the background
/// and changes the program when the launcher closes, or at once when the player asks.
/// </summary>
internal sealed class UpdateService
{
    private readonly UpdateManager? manager;
    private UpdateInfo? ready;

    internal UpdateService()
    {
        try
        {
            // LUXLAUNCHER_UPDATES points to a folder with packages, to try an update before publishing it.
            manager = Environment.GetEnvironmentVariable("LUXLAUNCHER_UPDATES") is { Length: > 0 } folder
                ? new UpdateManager(folder) : new UpdateManager(new GithubSource(AppInfo.Repository, null, false));
            if (!manager.IsInstalled) manager = null;
        }
        catch (Exception ex) when (ex is not OutOfMemoryException) { manager = null; }
    }

    /// <summary>False when the program was not installed by the installer, such as while developing.</summary>
    internal bool IsInstalled => manager != null;
    internal string? ReadyVersion => ready?.TargetFullRelease.Version.ToString();

    /// <returns>True when a new version was downloaded now.</returns>
    internal async Task<bool> DownloadAsync()
    {
        if (manager == null || await manager.CheckForUpdatesAsync() is not { } found || found.TargetFullRelease.Version.ToString() == ReadyVersion) return false;
        await manager.DownloadUpdatesAsync(found);
        ready = found;
        return true;
    }

    internal void ApplyWhenClosed(bool reopen)
    {
        if (ready != null) manager!.WaitExitThenApplyUpdates(ready.TargetFullRelease, silent: !reopen, restart: reopen);
        ready = null;
    }
}
