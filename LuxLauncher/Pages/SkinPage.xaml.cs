using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Imaging;
using LuxLauncher.Core;
using Microsoft.Win32;

namespace LuxLauncher.Pages;

public partial class SkinPage : UserControl
{
    private readonly Launcher launcher;
    private readonly Window window;
    private byte[]? chosen;
    private BitmapSource? shown;
    private string? accountSkin;

    internal SkinPage(Launcher launcher, Window window)
    {
        (this.launcher, this.window) = (launcher, window);
        InitializeComponent();
        launcher.Changed += Refresh;
        Refresh();
    }

    private void Refresh()
    {
        var account = launcher.Accounts.Current;
        var targets = launcher.Installations.Recent.Where(x => x.Loader == Loader.Fabric).ToArray();
        var before = OfflineTarget.SelectedItem;
        OfflineTarget.ItemsSource = targets;
        OfflineTarget.SelectedItem = targets.FirstOrDefault(x => x == before) ?? targets.FirstOrDefault();
        OfflineTarget.Visibility = account == null && targets.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        ApplyTitle.Text = account == null ? "Skin offline" : "Skin da conta " + account.Name;
        ApplyText.Text = account != null ? "A skin é enviada para sua conta do Minecraft e aparece para todos."
            : targets.Length == 0 ? "Sem conta Microsoft, a skin só aparece neste PC e precisa de uma instalação com Fabric. Crie uma ou entre na sua conta."
            : $"Aparece só neste PC, para o nick {launcher.Settings.Nickname}, usando o mod CustomSkinLoader.";
        ApplyButton.IsEnabled = chosen != null && !launcher.IsBusy && (account != null || targets.Length > 0);
        if (chosen == null) ShowAccountSkin(account);
    }

    private async void ShowAccountSkin(AccountInfo? account)
    {
        if (account?.SkinUrl == accountSkin) return;
        accountSkin = account?.SkinUrl;
        var skin = await SkinService.DownloadAsync(account?.SkinUrl);
        if (chosen != null || account?.SkinUrl != accountSkin) return;
        shown = skin;
        (account?.Slim == true ? Slim : Classic).IsChecked = true;
        Draw();
    }

    private void Draw()
    {
        if (Slim == null) return; // still reading the page
        Preview.Source = shown == null ? null : SkinService.DrawFront(shown, Slim.IsChecked == true);
        Empty.Visibility = shown == null ? Visibility.Visible : Visibility.Collapsed;
        Slim.IsEnabled = shown is not { PixelHeight: 32 };
    }

    private void Arms_Checked(object sender, RoutedEventArgs e) => Draw();

    private void Choose_Click(object sender, RoutedEventArgs e)
    {
        var picker = new OpenFileDialog { Title = "Escolha sua skin", Filter = "Skin (*.png)|*.png" };
        if (picker.ShowDialog(window) == true) Load(picker.FileName);
    }

    internal void Load(string path)
    {
        try
        {
            if (new FileInfo(path).Length > 1024 * 1024) throw new InvalidDataException("A imagem deve ter até 1 MB.");
            byte[] data = File.ReadAllBytes(path);
            shown = SkinService.Validate(data);
            chosen = data;
            if (shown.PixelHeight == 32) Classic.IsChecked = true;
            FileText.Text = Path.GetFileName(path);
            Draw();
            Refresh();
        }
        catch (Exception ex) when (ex is IOException or InvalidDataException or UnauthorizedAccessException or FileFormatException or NotSupportedException) { launcher.Notify(new(ex.Message, true)); }
    }

    private async void Apply_Click(object sender, RoutedEventArgs e)
    {
        if (chosen is not { } skin) return;
        bool slim = Slim.IsChecked == true;
        await launcher.RunJobAsync(async (progress, token) =>
        {
            progress.Report(new("Aplicando a skin..."));
            if (launcher.Accounts.Current != null)
            {
                string accessToken = (await launcher.Accounts.RenewAsync(token))!.AccessToken!;
                await SkinService.UploadAsync(accessToken, skin, slim, token);
                launcher.Notify(new("Skin enviada. Se o jogo estiver aberto, abra de novo para ver."));
            }
            else if (OfflineTarget.SelectedItem is Installation item)
            {
                await SkinService.ApplyOfflineAsync(item, launcher.Settings.Nickname, skin, launcher.Modrinth, token);
                launcher.Notify(new($"Skin aplicada em {item.Name}."));
            }
        });
    }
}
