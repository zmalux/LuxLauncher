using System.Windows;
using System.Windows.Controls;
using LuxLauncher.Core;

namespace LuxLauncher.Pages;

public partial class SettingsPage : UserControl
{
    private readonly Launcher launcher;
    private bool filling = true;

    internal SettingsPage(Launcher launcher)
    {
        this.launcher = launcher;
        InitializeComponent();
        var s = launcher.Settings;
        // The rest of Windows needs memory too.
        Ram.Maximum = Math.Max(2048, (SystemMemory.TotalMb - 2048) / 512 * 512);
        Ram.Value = s.MaximumRamMb;
        RamHint.Text = $"Este PC tem {SystemMemory.TotalMb / 1024.0:0} GB. Para a maioria dos mundos, {SystemMemory.SuggestedMb / 1024} GB bastam; modpacks grandes pedem mais.";
        FullScreen.IsChecked = s.FullScreen;
        WhilePlayingBox.SelectedIndex = (int)s.WhilePlaying;
        Presence.IsChecked = s.DiscordPresence;
        Animate.IsChecked = s.AnimateScene ?? SystemParameters.ClientAreaAnimation;
        ImportButton.Visibility = LegacyImport.IsAvailable ? Visibility.Visible : Visibility.Collapsed;
        About.Text = $"LuxLauncher {AppInfo.Version}, feito por zmalux. Não é um produto oficial do Minecraft e não tem ligação com a Mojang ou a Microsoft.";
        ShowValues();
        filling = false;
        launcher.Changed += ShowDiscord;
        ShowDiscord();
    }

    private void ShowValues()
    {
        var s = launcher.Settings;
        RamText.Text = $"{s.MaximumRamMb / 1024.0:0.#} GB";
        ScreenW.Text = s.ScreenWidth.ToString();
        ScreenH.Text = s.ScreenHeight.ToString();
        Jvm.Text = s.JvmArguments;
    }

    private void ShowDiscord() => DiscordStatus.Text = !launcher.Settings.DiscordPresence ? "Desligado."
        : launcher.Discord.User is { } user ? $"Conectado como {user}. Seu perfil mostra Minecraft, a versão e o tempo de jogo."
        : "Esperando o Discord abrir neste PC.";

    private void Save()
    {
        if (filling) return;
        var s = launcher.Settings;
        s.MaximumRamMb = (int)Ram.Value;
        if (int.TryParse(ScreenW.Text, out int w)) s.ScreenWidth = Math.Clamp(w, 640, 7680);
        if (int.TryParse(ScreenH.Text, out int h)) s.ScreenHeight = Math.Clamp(h, 360, 4320);
        s.JvmArguments = Jvm.Text.Trim();
        s.FullScreen = FullScreen.IsChecked == true;
        s.WhilePlaying = (WhilePlaying)WhilePlayingBox.SelectedIndex;
        s.AnimateScene = Animate.IsChecked == true;
        bool discord = s.DiscordPresence != (Presence.IsChecked == true);
        s.DiscordPresence = Presence.IsChecked == true;
        s.Save();
        ShowValues();
        if (discord) launcher.Discord.Refresh();
        launcher.RaiseChanged();
    }

    private void Ram_ValueChanged(object sender, RoutedPropertyChangedEventArgs<double> e) => Save();
    private void Save_Click(object sender, RoutedEventArgs e) => Save();
    private void Save_LostFocus(object sender, RoutedEventArgs e) => Save();
    private void Save_SelectionChanged(object sender, SelectionChangedEventArgs e) => Save();
    private void Data_Click(object sender, RoutedEventArgs e) => launcher.OpenPath(AppPaths.Root);
    private void Site_Click(object sender, RoutedEventArgs e) => launcher.OpenPath(AppInfo.Repository);

    private async void Import_Click(object sender, RoutedEventArgs e) => await ImportDialog.RunAsync(launcher);
}
