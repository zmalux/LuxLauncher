using System.Windows;
using System.Windows.Controls;
using LuxLauncher.Core;

namespace LuxLauncher.Pages;

public partial class ImportDialog : UserControl
{
    private readonly Launcher launcher;
    private readonly MainWindow window;

    internal ImportDialog(Launcher launcher, MainWindow window)
    {
        (this.launcher, this.window) = (launcher, window);
        InitializeComponent();
    }

    private void Close()
    {
        launcher.Settings.LegacyImportAnswered = true;
        launcher.Settings.Save();
        window.CloseOverlay();
    }

    private void Later_Click(object sender, RoutedEventArgs e) => Close();
    private async void Import_Click(object sender, RoutedEventArgs e) { Close(); await RunAsync(launcher); }

    internal static Task RunAsync(Launcher launcher) => launcher.RunJobAsync(async (progress, token) =>
    {
        int adopted = await LegacyImport.RunAsync(launcher.Installations, progress, token);
        launcher.Installations.Save();
        if (launcher.Accounts.Current == null && launcher.Accounts.Accounts.FirstOrDefault() is { } account) launcher.Accounts.Select(account.Id);
        launcher.Notify(new(adopted == 1 ? "1 instalação trazida do KoshLauncher." : $"{adopted} instalações trazidas do KoshLauncher."));
    });
}
