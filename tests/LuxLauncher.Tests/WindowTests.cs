using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using LuxLauncher.Core;
using LuxLauncher.Pages;
using LuxLauncher.UI;
using static LuxLauncher.Tests.Program;

namespace LuxLauncher.Tests;

/// <summary>Opens the real window outside the screen and takes a picture of every page.</summary>
internal static class WindowTests
{
    internal static async Task RunAsync(string pictures)
    {
        using var launcher = new Launcher();
        launcher.Settings.Nickname = "zmalux";
        if (!launcher.Installations.Items.Any(x => x.RunsMods))
        {
            var fabric = launcher.Installations.Add("Aventura com shaders", "fabric-loader-0.16.0-1.21.11", "1.21.11", Loader.Fabric);
            for (int i = 0; i < 24; i++) Touch(fabric, $"mods/mod{i}.jar");
            Touch(fabric, "saves/Casa/level.dat"); Touch(fabric, "saves/Ilha/level.dat");
            fabric.LastPlayed = DateTimeOffset.Now; fabric.SecondsPlayed = 3600 * 41;
            var forge = launcher.Installations.Add("Create 1.20.1", "1.20.1-forge-47.4.32", "1.20.1", Loader.Forge);
            for (int i = 0; i < 112; i++) Touch(forge, $"mods/mod{i}.jar");
            forge.LastPlayed = DateTimeOffset.Now.AddDays(-1); forge.SecondsPlayed = 3600 * 9;
            launcher.Installations.Add("PvP clássico", "1.8.9-OptiFine_HD_U_M5", "1.8.9", Loader.OptiFine).LastPlayed = DateTimeOffset.Now.AddDays(-6);
            launcher.Installations.Save();
            launcher.Select(fabric);
        }

        var window = new MainWindow(launcher) { WindowStartupLocation = WindowStartupLocation.Manual, Left = -8000, Top = 0, ShowInTaskbar = false, ShowActivated = false };
        window.Show();
        await Task.Delay(2500);
        var root = (FrameworkElement)window.FindName("Root");
        var play = (Button)Page(window).FindName("PlayButton");
        Check(play.IsEnabled, "Jogar is ready");

        foreach (var (width, height) in new[] { (1200, 780), (980, 640), (1600, 1000) })
        {
            (window.Width, window.Height) = (width, height);
            foreach (string name in new[] { "Home", "Installations", "Explore", "Skin", "Settings" })
            {
                ((RadioButton)window.FindName(name + "Nav")).IsChecked = true;
                await Task.Delay(name == "Explore" && width == 1200 ? 2500 : 350);
                if (name == "Skin" && width == 1200) { string file = Path.Combine(pictures, "skin.png"); File.WriteAllBytes(file, SampleSkin()); ((SkinPage)Page(window)).Load(file); await Task.Delay(100); }
                Save(root, Path.Combine(pictures, $"{name}-{width}.png"));
                Check(Overflowing(Page(window)) is not { } bad, $"{name} fits {width} x {height}" + (Overflowing(Page(window)) is { } found ? ": " + found : ""));
            }
        }

        (window.Width, window.Height) = (1200, 780);
        ((RadioButton)window.FindName("HomeNav")).IsChecked = true;
        foreach (var (name, dialog) in new (string, UserControl)[] { ("accounts", new AccountsDialog(launcher, window)), ("new", new NewInstallationDialog(launcher, window)), ("import", new ImportDialog(launcher, window)), ("modpack", new NewInstallationDialog(launcher, window, modpack: true)), ("export", new ExportDialog(launcher, window, launcher.Installations.Items.First(x => x.RunsMods))) })
        {
            window.ShowOverlay(dialog);
            await Task.Delay(name is "new" or "modpack" ? 2500 : 400);
            Save(root, Path.Combine(pictures, $"dialog-{name}.png"));
            window.CloseOverlay();
        }

        // A Rust version of an old server, as a player would add it.
        var rust = new NewInstallationDialog(launcher, window);
        window.ShowOverlay(rust);
        await Task.Delay(1500);
        ((TextBox)rust.FindName("Filter")).Text = "1.16.5";
        var choice = ((WrapPanel)rust.FindName("LoaderChoices")).Children.Cast<RadioButton>().Single(x => (string)x.Tag == "Rust");
        for (int i = 0; i < 40 && !choice.IsEnabled; i++) await Task.Delay(250);
        await Task.Delay(1500);
        Check(choice.IsEnabled, "1.16.5 is offered in Rust");
        choice.IsChecked = true;
        await Task.Delay(300);
        Save(root, Path.Combine(pictures, "dialog-rust.png"));
        ((Button)rust.FindName("Create")).RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Primitives.ButtonBase.ClickEvent));
        for (int i = 0; i < 40 && !launcher.Installations.Items.Any(x => x.IsRust); i++) await Task.Delay(100);
        var old = launcher.Installations.Items.Single(x => x.IsRust);
        Check(old is { Minecraft: "1.16.5", Name: "Minecraft 1.16.5 em Rust", IsFixed: false }, "a Rust version is an installation like the others");
        window.OpenInstallation(old, "Options");
        await Task.Delay(400);
        Check(((FrameworkElement)Page(window).FindName("JavaCard")).Visibility == Visibility.Collapsed, "a Rust version has no Java options");
        Save(root, Path.Combine(pictures, "installation-rust.png"));
        window.GoToInstallations();
        await Task.Delay(300);
        Save(root, Path.Combine(pictures, "Installations-rust.png"));

        var full = launcher.Installations.Items.First(x => x.RunsMods);
        File.WriteAllBytes(Path.Combine(Directory.CreateDirectory(Path.Combine(full.Directory, "screenshots")).FullName, "2026-12-27.png"), CoreTests.Png(64, 64, Enumerable.Repeat((byte)200, 64 * 64 * 4).ToArray()));
        Touch(full, "launcher-logs/2026-12-27.log");
        File.WriteAllText(Path.Combine(full.Directory, "launcher-logs", "2026-12-27.log"), string.Join('\n', Enumerable.Range(0, 60).Select(x => $"[19:0{x % 10}:00] [Render thread/INFO]: Loading mod {x}")));
        InstallationPicture.Save(full, CoreTests.Png(64, 64, Enumerable.Repeat((byte)170, 64 * 64 * 4).ToArray()));
        foreach (string tab in new[] { "Content", "Worlds", "Pictures", "Logs", "Options" })
            foreach (var (width, height) in new[] { (1200, 780), (980, 640) })
            {
                (window.Width, window.Height) = (width, height);
                window.OpenInstallation(full, tab);
                await Task.Delay(500);
                Save(root, Path.Combine(pictures, $"installation-{tab}-{width}.png"));
                Check(Overflowing(Page(window)) is not { } bad, $"{tab} fits {width} x {height}");
            }
        Check(((InstallationIcon)Page(window).FindName("Picture")).Item == full, "the page shows the installation's picture");
        window.GoToExplore(full);
        await Task.Delay(300);
        Check(Page(window) is ExplorePage explore && ((ComboBox)explore.FindName("Target")).SelectedItem == full, "adding content aims at the installation");
        window.GoToInstallations();
        Check(Page(window) is InstallationsPage, "the list comes back");
        ((RadioButton)window.FindName("HomeNav")).IsChecked = true;
        play = (Button)Page(window).FindName("PlayButton");

        var running = launcher.RunJobAsync(async (progress, token) => { progress.Report(new("Baixando Minecraft: 1204 de 3911 arquivos", 31)); await Task.Delay(Timeout.Infinite, token); });
        await Task.Delay(200);
        Check(launcher.IsBusy && !play.IsEnabled, "Jogar is locked during a download");
        Save(root, Path.Combine(pictures, "job.png"));
        Check(!await launcher.RunJobAsync((_, _) => Task.CompletedTask), "two jobs never run together");
        launcher.CancelJob();
        Check(!await running && !launcher.IsBusy && play.IsEnabled, "cancelling frees the launcher");
        await launcher.RunJobAsync((_, _) => throw new IOException("Disco cheio."));
        await Task.Delay(100);
        Check(((TextBlock)window.FindName("NoticeText")).Text == "Disco cheio.", "errors appear in the window");
        Save(root, Path.Combine(pictures, "notice.png"));
        window.Close();
    }

    private static FrameworkElement Page(MainWindow window) => (FrameworkElement)((ContentControl)window.FindName("Page")).Content;

    private static void Touch(Installation item, string file)
    {
        string path = Path.Combine(item.Directory, file);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllBytes(path, []);
    }

    /// <summary>A visible button or field that starts or ends outside the page's width.</summary>
    private static string? Overflowing(FrameworkElement page)
    {
        foreach (var control in Children(page).OfType<Control>().Where(x => x is Button or TextBox or ComboBox or RadioButton && x.IsVisible && x.ActualWidth > 0))
        {
            var area = control.TransformToAncestor(page).TransformBounds(new Rect(control.RenderSize));
            if (area.Left < -1 || area.Right > page.ActualWidth + 1) return $"{control.GetType().Name} {control.Name} {area}";
        }
        return null;
    }

    private static IEnumerable<DependencyObject> Children(DependencyObject parent)
    {
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i);
            yield return child;
            foreach (var inner in Children(child)) yield return inner;
        }
    }

    private static void Save(FrameworkElement root, string path)
    {
        root.UpdateLayout();
        var bitmap = new RenderTargetBitmap((int)root.ActualWidth, (int)root.ActualHeight, 96, 96, PixelFormats.Pbgra32);
        var visual = new DrawingVisual();
        using (var draw = visual.RenderOpen())
        {
            var area = new Rect(0, 0, root.ActualWidth, root.ActualHeight);
            draw.DrawRectangle((Brush)Application.Current.FindResource("Night"), null, area);
            draw.DrawRectangle(new VisualBrush(root) { Stretch = Stretch.None, ViewboxUnits = BrushMappingMode.Absolute, Viewbox = area }, null, area);
        }
        bitmap.Render(visual);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(bitmap));
        using var stream = File.Create(path);
        encoder.Save(stream);
    }

    /// <summary>A purple character painted here, so no one's skin is stored in the repository.</summary>
    private static byte[] SampleSkin()
    {
        var pixels = new byte[64 * 64 * 4];
        void Fill(int x, int y, int w, int h, uint c)
        {
            for (int j = y; j < y + h; j++) for (int i = x; i < x + w; i++) { int at = (j * 64 + i) * 4; (pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]) = ((byte)c, (byte)(c >> 8), (byte)(c >> 16), 255); }
        }
        Fill(8, 8, 8, 8, 0xF2C7A8); Fill(8, 8, 8, 3, 0x5B2FA8); Fill(8, 8, 1, 7, 0x5B2FA8); Fill(15, 8, 1, 7, 0x5B2FA8);
        Fill(10, 12, 1, 2, 0x2A1650); Fill(13, 12, 1, 2, 0x2A1650); Fill(9, 14, 1, 1, 0xFF9BD4); Fill(14, 14, 1, 1, 0xFF9BD4);
        Fill(20, 20, 8, 12, 0xA66BFF); Fill(23, 22, 2, 6, 0xFFE9B8); Fill(21, 24, 6, 2, 0xFFE9B8);
        foreach (var (x, y) in new[] { (44, 20), (36, 52) }) { Fill(x, y, 4, 12, 0x7C46DB); Fill(x, y + 9, 4, 3, 0xF2C7A8); }
        foreach (var (x, y) in new[] { (4, 20), (20, 52) }) { Fill(x, y, 4, 12, 0x34205E); Fill(x, y + 9, 4, 3, 0xFF9BD4); }
        return CoreTests.Png(64, 64, pixels);
    }
}
