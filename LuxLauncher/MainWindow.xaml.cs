using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Threading;
using LuxLauncher.Core;
using LuxLauncher.Pages;

namespace LuxLauncher;

public partial class MainWindow : Window
{
    private readonly Launcher launcher;
    private readonly Dictionary<object, UserControl> pages = [];
    private readonly DispatcherTimer noticeTimer = new();
    private Action? noticeAction;
    private IInputElement? focusBeforeOverlay;
    private bool closeWhenGameEnds, closeConfirmed;

    internal MainWindow(Launcher launcher)
    {
        this.launcher = launcher;
        InitializeComponent();
        noticeTimer.Tick += (_, _) => HideNotice();
        launcher.JobChanged += ShowJob;
        launcher.Noticed += ShowNotice;
        launcher.GameStarted += OnGameStarted;
        launcher.GameEnded += OnGameEnded;
        HomeNav.IsChecked = true;
        Loaded += async (_, _) =>
        {
            launcher.Discord.Refresh();
            await launcher.RefreshVersionsAsync();
            if (LegacyImport.IsAvailable && !launcher.Settings.LegacyImportAnswered) ShowOverlay(new ImportDialog(launcher, this));
        };
        StateChanged += (_, _) => Root.Margin = WindowState == WindowState.Maximized ? MaximizedInset() : default;
    }

    /// <summary>A maximized window without the system frame hangs over the screen by the size of that frame.</summary>
    private static Thickness MaximizedInset()
    {
        var frame = SystemParameters.WindowResizeBorderThickness;
        return new(frame.Left + 4, frame.Top + 4, frame.Right + 4, frame.Bottom + 4);
    }

    private void Nav_Checked(object sender, RoutedEventArgs e)
    {
        if (!pages.TryGetValue(sender, out var page))
            pages[sender] = page = sender == HomeNav ? new HomePage(launcher, this) : sender == InstallationsNav ? new InstallationsPage(launcher, this)
                : sender == ExploreNav ? new ExplorePage(launcher) : sender == SkinNav ? new SkinPage(launcher, this) : new SettingsPage(launcher);
        Page.Content = page;
    }

    internal void GoToInstallations()
    {
        InstallationsNav.IsChecked = true;
        Page.Content = pages[InstallationsNav];
    }

    internal void GoToExplore(Installation item)
    {
        ExploreNav.IsChecked = true;
        ((ExplorePage)pages[ExploreNav]).Fill(item);
    }

    internal void OpenInstallation(Installation item, string tab = "Content")
    {
        GoToInstallations();
        var page = new InstallationPage(launcher, this, item);
        page.Show(tab);
        Page.Content = page;
    }

    internal void ShowOverlay(UserControl content)
    {
        focusBeforeOverlay ??= Keyboard.FocusedElement;
        OverlayContent.Content = content;
        Overlay.Visibility = Visibility.Visible;
        Dispatcher.InvokeAsync(() => content.MoveFocus(new TraversalRequest(FocusNavigationDirection.First)), DispatcherPriority.Input);
    }

    internal void CloseOverlay()
    {
        Overlay.Visibility = Visibility.Collapsed;
        OverlayContent.Content = null;
        focusBeforeOverlay?.Focus();
        focusBeforeOverlay = null;
    }

    protected override void OnPreviewKeyDown(KeyEventArgs e)
    {
        if (e.Key == Key.Escape && Overlay.Visibility == Visibility.Visible && OverlayContent.Content is not ImportDialog) { CloseOverlay(); e.Handled = true; }
        base.OnPreviewKeyDown(e);
    }

    private void ShowNotice(Notice notice)
    {
        NoticeText.Text = notice.Text;
        NoticeBox.Stroke = (System.Windows.Media.Brush)FindResource(notice.IsError ? "Alert" : "Lilac");
        noticeAction = notice.Action;
        NoticeAction.Content = notice.ActionText;
        NoticeAction.Visibility = notice.Action == null ? Visibility.Collapsed : Visibility.Visible;
        NoticeBox.Visibility = Visibility.Visible;
        noticeTimer.Stop();
        noticeTimer.Interval = TimeSpan.FromSeconds(notice.IsError || notice.Action != null ? 20 : 6);
        noticeTimer.Start();
    }

    private void HideNotice()
    {
        noticeTimer.Stop();
        NoticeBox.Visibility = Visibility.Collapsed;
    }

    private void NoticeClose_Click(object sender, RoutedEventArgs e) => HideNotice();
    private void NoticeAction_Click(object sender, RoutedEventArgs e) { HideNotice(); noticeAction?.Invoke(); }

    private void ShowJob()
    {
        JobBar.Visibility = launcher.IsBusy ? Visibility.Visible : Visibility.Collapsed;
        JobText.Text = launcher.Job.Text;
        JobProgress.IsIndeterminate = launcher.Job.Percent == null;
        JobProgress.Value = launcher.Job.Percent ?? 0;
        JobPercent.Text = launcher.Job.Percent is { } percent ? $"{percent:0}%" : "";
    }

    private void CancelJob_Click(object sender, RoutedEventArgs e) => launcher.CancelJob();

    private void OnGameStarted()
    {
        if (launcher.Settings.WhilePlaying == WhilePlaying.Minimize) WindowState = WindowState.Minimized;
        else if (launcher.Settings.WhilePlaying == WhilePlaying.Hide) Hide();
    }

    private void OnGameEnded()
    {
        if (closeWhenGameEnds) { Close(); return; }
        if (launcher.Settings.WhilePlaying != WhilePlaying.KeepOpen) BringBack();
    }

    internal void BringBack()
    {
        closeWhenGameEnds = false;
        Show();
        if (WindowState == WindowState.Minimized) WindowState = WindowState.Normal;
        Activate();
    }

    protected override void OnClosing(CancelEventArgs e)
    {
        base.OnClosing(e);
        if (launcher.Running is { IsHorizon: false })
        {
            // The launcher keeps the game's log and play time, so it only leaves the screen until the game ends.
            e.Cancel = true;
            closeWhenGameEnds = true;
            Hide();
        }
        else if (launcher.IsBusy && !closeConfirmed)
        {
            e.Cancel = true;
            ShowOverlay(new ConfirmDialog(this, "Cancelar e fechar?", launcher.Job.Text + " Se fechar agora, esta tarefa será cancelada.", "Fechar o launcher", () =>
            {
                closeConfirmed = true;
                launcher.CancelJob();
                Close();
            }));
        }
    }

    private void Minimize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;
    private void Maximize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
    private void Close_Click(object sender, RoutedEventArgs e) => Close();
}
