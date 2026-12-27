using System.Windows;
using System.Windows.Controls;
using LuxLauncher.Core;

namespace LuxLauncher.Pages;

public partial class AccountsDialog : UserControl
{
    private readonly Launcher launcher;
    private readonly MainWindow window;
    private readonly CancellationTokenSource closing = new();

    private sealed record Row(string Id, string Name, Visibility Mark);

    internal AccountsDialog(Launcher launcher, MainWindow window)
    {
        (this.launcher, this.window) = (launcher, window);
        InitializeComponent();
        Nickname.Text = launcher.Settings.Nickname;
        Unloaded += (_, _) => closing.Cancel();
        Refresh();
    }

    private void Refresh()
    {
        var accounts = launcher.Accounts;
        List.ItemsSource = accounts.Accounts.Select(x => new Row(x.Id, x.Name, x.Id == accounts.Current?.Id ? Visibility.Visible : Visibility.Hidden)).ToArray();
        SignIn.Content = accounts.Accounts.Count == 0 ? "Entrar com a Microsoft" : "Adicionar outra conta";
    }

    private async void SignIn_Click(object sender, RoutedEventArgs e)
    {
        SignIn.IsEnabled = false;
        Status.Text = "Continue na janela da Microsoft...";
        try
        {
            var account = await launcher.Accounts.SignInAsync(closing.Token);
            launcher.Notify(new($"Bem-vindo(a), {account.Name}!"));
            if (!closing.IsCancellationRequested) window.CloseOverlay();
        }
        catch (Exception ex) when (ex is not OutOfMemoryException) { Status.Text = AccountService.Explain(ex); }
        finally { SignIn.IsEnabled = true; }
    }

    private void Select_Click(object sender, RoutedEventArgs e)
    {
        launcher.Accounts.Select(((Row)((Button)sender).DataContext).Id);
        window.CloseOverlay();
    }

    private async void SignOut_Click(object sender, RoutedEventArgs e)
    {
        try { await launcher.Accounts.SignOutAsync(((Row)((Button)sender).DataContext).Id); }
        catch (Exception ex) when (ex is not OutOfMemoryException) { Status.Text = AccountService.Explain(ex); }
        Refresh();
    }

    private void Offline_Click(object sender, RoutedEventArgs e)
    {
        string name = Nickname.Text.Trim();
        if (!AccountService.IsValidNickname(name)) { Status.Text = "O nick precisa ter de 3 a 16 letras sem acento, números ou _."; return; }
        launcher.Settings.Nickname = name;
        launcher.Accounts.Select(null);
        window.CloseOverlay();
    }

    private void Close_Click(object sender, RoutedEventArgs e) => window.CloseOverlay();
}
