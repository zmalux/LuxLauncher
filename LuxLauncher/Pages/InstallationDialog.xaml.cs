using System.IO;
using System.Windows;
using System.Windows.Controls;
using LuxLauncher.Core;
using Microsoft.Win32;

namespace LuxLauncher.Pages;

public partial class InstallationDialog : UserControl
{
    private readonly Launcher launcher;
    private readonly MainWindow window;
    private readonly Installation item;

    internal InstallationDialog(Launcher launcher, MainWindow window, Installation item)
    {
        (this.launcher, this.window, this.item) = (launcher, window, item);
        InitializeComponent();
        NameBox.Text = item.Name;
        ModsPanel.Visibility = item.RunsMods ? Visibility.Visible : Visibility.Collapsed;
        Backup.IsEnabled = item.WorldCount > 0;
        Refresh();
    }

    private void Refresh()
    {
        Heading.Text = item.Name;
        Mods.ItemsSource = InstallationFiles.Mods(item);
        NoMods.Visibility = Mods.Items.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    /// <summary>File changes fail while the game is open; the player sees why.</summary>
    private void Change(Action action)
    {
        try { action(); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { launcher.Notify(new("Não foi possível mudar o arquivo. Feche o jogo e tente de novo.", true)); }
        Refresh();
        launcher.RaiseChanged();
    }

    private void Rename_Click(object sender, RoutedEventArgs e)
    {
        if (NameBox.Text.Trim().Length == 0) return;
        item.Name = NameBox.Text.Trim();
        launcher.Installations.Save();
        Refresh();
    }

    private void Mod_Click(object sender, RoutedEventArgs e) => Change(() => InstallationFiles.Switch((InstallationFiles.ModFile)((FrameworkElement)sender).DataContext));

    private void AddMods_Click(object sender, RoutedEventArgs e)
    {
        var picker = new OpenFileDialog { Title = "Adicionar mods", Filter = "Mods (*.jar)|*.jar", Multiselect = true };
        if (picker.ShowDialog(window) == true) Change(() => InstallationFiles.AddMods(item, picker.FileNames));
    }

    private async void Backup_Click(object sender, RoutedEventArgs e)
    {
        var picker = new SaveFileDialog { Title = "Onde guardar o backup", Filter = "Arquivo ZIP (*.zip)|*.zip", FileName = $"{item.Id}-mundos-{DateTime.Now:yyyy-MM-dd}.zip" };
        if (picker.ShowDialog(window) != true) return;
        window.CloseOverlay();
        if (await launcher.RunJobAsync((progress, token) => InstallationFiles.BackupWorldsAsync(item, picker.FileName, progress, token)))
            launcher.Notify(new("Backup dos mundos pronto."));
    }

    private void Folder_Click(object sender, RoutedEventArgs e)
    {
        Directory.CreateDirectory(item.Directory);
        launcher.OpenPath(item.Directory);
    }

    private void Remove_Click(object sender, RoutedEventArgs e)
    {
        if (item == launcher.Running) { launcher.Notify(new("Feche o jogo antes de remover esta instalação.", true)); return; }
        string worlds = item.WorldCount switch { 0 => "", 1 => " O mundo dela vai junto.", var n => $" Os {n} mundos dela vão juntos." };
        window.ShowOverlay(new ConfirmDialog(window, $"Remover {item.Name}?", "A pasta da instalação vai para a Lixeira do Windows." + worlds, "Remover", () =>
        {
            try { launcher.Installations.Remove(item); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or OperationCanceledException) { launcher.Notify(new("Não foi possível remover: " + ex.Message, true)); }
        }));
    }

    private void Close_Click(object sender, RoutedEventArgs e) => window.CloseOverlay();
}
