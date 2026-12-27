using System.Windows;
using System.Windows.Controls;
using LuxLauncher.Core;

namespace LuxLauncher.Pages;

public partial class HomePage : UserControl
{
    private readonly Launcher launcher;
    private readonly MainWindow window;
    private bool filling;
    private string? shownSkin;

    internal HomePage(Launcher launcher, MainWindow window)
    {
        (this.launcher, this.window) = (launcher, window);
        InitializeComponent();
        launcher.Changed += Refresh;
        Refresh();
        Loaded += async (_, _) => { if (News.ItemsSource == null) await LoadNewsAsync(); };
        // A tall window shows more of the garden; a short one still reaches the installations.
        SizeChanged += (_, e) => Hero.Height = Math.Clamp(e.NewSize.Height * 0.56, 350, 620);
    }

    private void Refresh()
    {
        var item = launcher.Selected;
        filling = true;
        Picker.ItemsSource = launcher.All.ToArray();
        Picker.SelectedItem = item;
        filling = false;
        Recent.ItemsSource = launcher.All.Take(4).ToArray();
        SelectedName.Text = item?.Name ?? "LuxLauncher";
        SelectedInfo.Text = item == null ? "Carregando as versões do Minecraft..."
            : string.Join("    ", new[] { item.Subtitle, item.LastPlayedText, item.TimePlayedText }.Where(x => x.Length > 0));
        PlayText.Text = launcher.Running != null ? "Jogando" : launcher.IsBusy ? "Preparando" : "Jogar";
        PlayButton.IsEnabled = item != null && launcher.Running == null && !launcher.IsBusy;
        Picker.IsEnabled = !launcher.IsBusy && launcher.Running == null;
        Scene.IsAnimated = launcher.Settings.AnimateScene ?? SystemParameters.ClientAreaAnimation;

        var account = launcher.Accounts.Current;
        PlayerName.Text = launcher.Accounts.PlayerName;
        AccountKind.Text = account == null ? "Offline" : "Conta Microsoft";
        ShowFace(account?.SkinUrl);
    }

    private async void ShowFace(string? url)
    {
        if (url == shownSkin) return;
        shownSkin = url;
        Face.Source = null;
        var skin = await SkinService.DownloadAsync(url);
        if (url == shownSkin && skin != null) Face.Source = SkinService.DrawFace(skin);
    }

    private async Task LoadNewsAsync()
    {
        try
        {
            News.ItemsSource = await VersionCatalog.GetNotesAsync(4);
            NewsTitle.Visibility = Visibility.Visible;
        }
        catch (Exception ex) when (ex is not OutOfMemoryException) { } // The page works without the news.
    }

    private void Picker_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!filling && Picker.SelectedItem is Installation item) launcher.Select(item);
    }

    private async void Play_Click(object sender, RoutedEventArgs e) { if (launcher.Selected is { } item) await launcher.PlayAsync(item); }

    private void Recent_Click(object sender, RoutedEventArgs e)
    {
        if (!launcher.IsBusy && launcher.Running == null) launcher.Select((Installation)((Button)sender).DataContext);
        Scroller.ScrollToTop();
    }

    private void All_Click(object sender, RoutedEventArgs e) => window.GoToInstallations();
    private void Account_Click(object sender, RoutedEventArgs e) => window.ShowOverlay(new AccountsDialog(launcher, window));
    private void News_Click(object sender, RoutedEventArgs e) => launcher.OpenPath(((PatchNote)((Button)sender).DataContext).PageUrl);
}
