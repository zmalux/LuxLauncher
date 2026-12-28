using System.Windows;
using System.Windows.Controls;
using LuxLauncher.Core;
using Microsoft.Win32;

namespace LuxLauncher.Pages;

public partial class InstallationsPage : UserControl
{
    private readonly Launcher launcher;
    private readonly MainWindow window;

    internal InstallationsPage(Launcher launcher, MainWindow window)
    {
        (this.launcher, this.window) = (launcher, window);
        InitializeComponent();
        launcher.Changed += Refresh;
        Refresh();
    }

    private void Refresh()
    {
        List.ItemsSource = launcher.All.ToArray();
        HorizonOffer.Visibility = launcher.Horizon.Count > 0 ? Visibility.Collapsed : Visibility.Visible;
    }

    private static Installation Item(object sender) => (Installation)((FrameworkElement)sender).DataContext;

    private async void Play_Click(object sender, RoutedEventArgs e) => await launcher.PlayAsync(Item(sender));
    private void New_Click(object sender, RoutedEventArgs e) => window.ShowOverlay(new NewInstallationDialog(launcher, window));
    private void Manage_Click(object sender, RoutedEventArgs e) => HorizonService.OpenWindow(Item(sender).Program!);
    private async void Horizon_Click(object sender, RoutedEventArgs e) => await launcher.InstallHorizonAsync();

    private void Folder_Click(object sender, RoutedEventArgs e)
    {
        System.IO.Directory.CreateDirectory(Item(sender).Directory);
        launcher.OpenPath(Item(sender).Directory);
    }

    private void Options_Click(object sender, RoutedEventArgs e) => window.OpenInstallation(Item(sender));
    private void Row_Click(object sender, System.Windows.Input.MouseButtonEventArgs e) { if (!Item(sender).IsHorizon) window.OpenInstallation(Item(sender)); }
    private void Modpack_Click(object sender, RoutedEventArgs e) => window.ShowOverlay(new NewInstallationDialog(launcher, window, modpack: true));

    private async void Import_Click(object sender, RoutedEventArgs e)
    {
        var picker = new OpenFileDialog { Title = "Importar modpack", Filter = "Modpacks (*.mrpack, *.zip)|*.mrpack;*.zip" };
        if (picker.ShowDialog(window) != true) return;
        await launcher.RunJobAsync(async (progress, token) =>
        {
            var item = await launcher.Modpacks.InstallFileAsync(picker.FileName, null, launcher.CurseForge, progress, token);
            launcher.Select(item);
            launcher.Notify(new($"{item.Name} está pronto para jogar."));
        });
    }
}
