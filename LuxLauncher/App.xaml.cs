using System.Windows;
using LuxLauncher.Core;

namespace LuxLauncher;

public partial class App : Application
{
    private EventWaitHandle? showSignal;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        // A second start brings the open launcher back instead of writing to the same files twice.
        string id = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(AppPaths.Root.ToLowerInvariant())))[..16];
        showSignal = new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\LuxLauncher-" + id, out bool first);
        if (!first)
        {
            showSignal.Set();
            Shutdown();
            return;
        }
        DispatcherUnhandledException += (_, args) =>
        {
            args.Handled = true;
            MessageBox.Show("O LuxLauncher encontrou um erro inesperado.\n\n" + args.Exception.Message, AppInfo.Name, MessageBoxButton.OK, MessageBoxImage.Error);
        };
        Launcher launcher;
        try { launcher = new Launcher(); }
        catch (Exception ex) when (ex is System.IO.IOException or UnauthorizedAccessException)
        {
            MessageBox.Show("Não foi possível abrir a pasta de dados do LuxLauncher.\n\n" + ex.Message, AppInfo.Name, MessageBoxButton.OK, MessageBoxImage.Error);
            Shutdown();
            return;
        }
        var window = new MainWindow(launcher);
        ThreadPool.RegisterWaitForSingleObject(showSignal, (_, _) => Dispatcher.InvokeAsync(window.BringBack), null, Timeout.Infinite, false);
        bool reopen = false;
        window.Closed += (_, _) =>
        {
            launcher.Dispose();
            try { launcher.Updates.ApplyWhenClosed(reopen); } catch (Exception ex) when (ex is not OutOfMemoryException) { } // The next start tries again.
            Shutdown();
        };
        window.Show();
        _ = launcher.KeepUpdatedAsync(() => { reopen = true; window.Close(); });
    }
}
