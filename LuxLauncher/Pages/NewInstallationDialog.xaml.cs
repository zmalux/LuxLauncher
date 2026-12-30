using System.Windows;
using System.Windows.Controls;
using LuxLauncher.Core;

namespace LuxLauncher.Pages;

public partial class NewInstallationDialog : UserControl
{
    private readonly Launcher launcher;
    private readonly MainWindow window;
    private IReadOnlyList<GameVersion> all = [];
    private Task<OptifineRelease[]>? optifine;
    private Loader loader = Loader.Vanilla;
    private readonly Installation? change;
    private readonly bool modpack;
    private bool nameIsMine, naming;

    /// <param name="modpack">Starts a modpack: a loader is needed, and the content comes next.</param>
    /// <param name="change">Moves this installation to another version instead of creating one.</param>
    internal NewInstallationDialog(Launcher launcher, MainWindow window, bool modpack = false, Installation? change = null)
    {
        (this.launcher, this.window, this.modpack, this.change) = (launcher, window, modpack, change);
        InitializeComponent();
        if (modpack)
        {
            Heading.Text = "Novo modpack";
            Create.Content = "Criar modpack";
            foreach (RadioButton choice in LoaderChoices.Children) if (LoaderOf(choice) is Loader.Vanilla or Loader.OptiFine or Loader.Rust) choice.Visibility = Visibility.Collapsed;
            Choose(Loader.Fabric);
        }
        if (change != null)
        {
            Heading.Text = "Mudar versão";
            Create.Content = "Mudar versão";
            NamePanel.Visibility = Visibility.Collapsed;
            Channel.SelectedItem = Channel.Items.Cast<ComboBoxItem>().FirstOrDefault(x => (string)x.Tag == change.Channel) ?? Channel.SelectedItem;
            Choose(change.Loader);
        }
        Loaded += async (_, _) => await LoadAsync();
        UpdateName();
    }

    private async Task LoadAsync()
    {
        try
        {
            all = (await launcher.Versions.GetAsync()).Versions;
            ShowVersions();
            if (change != null && all.FirstOrDefault(x => x.Id == change.Minecraft) is { } now) { Versions.SelectedItem = now; Versions.ScrollIntoView(now); }
        }
        catch (Exception ex) when (ex is not OutOfMemoryException) { LoaderStatus.Text = "A lista de versões não carregou. " + Launcher.Explain(ex); }
    }

    private GameVersion? Version => Versions.SelectedItem as GameVersion;

    private void ShowVersions()
    {
        string channel = (string)((ComboBoxItem)Channel.SelectedItem).Tag;
        var before = Version;
        var shown = all.Where(x => x.Type == channel && x.Id.Contains(Filter.Text.Trim(), StringComparison.OrdinalIgnoreCase)).ToArray();
        Versions.ItemsSource = shown;
        Versions.SelectedItem = shown.Contains(before) ? before : shown.FirstOrDefault();
    }

    private void Filter_Changed(object sender, TextChangedEventArgs e) => ShowVersions();
    private void Channel_Changed(object sender, SelectionChangedEventArgs e) { if (Versions != null) ShowVersions(); }

    private async void Version_Changed(object sender, SelectionChangedEventArgs e)
    {
        UpdateName();
        if (Version is not { } version) return;
        LoaderStatus.Text = "Vendo quais loaders funcionam...";
        optifine ??= OptifineService.GetCatalogAsync(CancellationToken.None);
        var available = new HashSet<Loader>(await launcher.Loaders.GetAvailableAsync(version.Id)) { Loader.Vanilla };
        OptifineRelease[] editions = [];
        try { editions = [.. (await optifine).Where(x => x.Minecraft == version.Id).OrderBy(x => x.Preview)]; }
        catch (Exception ex) when (ex is not OutOfMemoryException) { optifine = null; }
        if (version != Version) return;
        Optifine.ItemsSource = editions;
        Optifine.SelectedIndex = editions.Length > 0 ? 0 : -1;
        if (editions.Length > 0) available.Add(Loader.OptiFine);
        if (RustService.Supports(version.Id)) available.Add(Loader.Rust);
        foreach (RadioButton choice in LoaderChoices.Children) choice.IsEnabled = available.Contains(LoaderOf(choice));
        if (modpack) available.ExceptWith([Loader.Vanilla, Loader.OptiFine, Loader.Rust]);
        if (!available.Contains(loader) && available.Count > 0) Choose(available.OrderBy(x => x).First());
        Create.IsEnabled = available.Count > 0;
        LoaderStatus.Text = !available.Any(x => x is not (Loader.Vanilla or Loader.OptiFine or Loader.Rust)) ? "Nenhum loader de mods foi publicado para esta versão." : "";
    }

    private void Choose(Loader wanted) => LoaderChoices.Children.Cast<RadioButton>().First(x => LoaderOf(x) == wanted).IsChecked = true;
    private static Loader LoaderOf(object choice) => Enum.Parse<Loader>((string)((RadioButton)choice).Tag);

    private void Loader_Checked(object sender, RoutedEventArgs e)
    {
        loader = LoaderOf(sender);
        if (NameBox == null) return; // still reading the page
        Optifine.Visibility = LocalOptifine.Visibility = loader == Loader.OptiFine ? Visibility.Visible : Visibility.Collapsed;
        UpdateName();
    }

    private void UpdateName()
    {
        RustHint.Visibility = loader == Loader.Rust ? Visibility.Visible : Visibility.Collapsed;
        RustHint.Text = $"Entra em servidores {(Version?.Id == RustService.Newest ? "da 1.16.5 até a " + RustService.Newest : Version?.Id)}. Mundos de um jogador usam sempre os blocos e as regras da {RustService.Newest}. Pede uma conta Microsoft com o jogo.";
        Create.IsEnabled = Version != null;
        if (nameIsMine || Version == null) return;
        naming = true;
        NameBox.Text = modpack ? "Meu modpack" : loader switch { Loader.Vanilla => "Minecraft " + Version.Id, Loader.Rust => $"Minecraft {Version.Id} em Rust", _ => $"{loader} {Version.Id}" };
        naming = false;
    }

    /// <summary>The file's own name says which version it is for.</summary>
    private async void LocalOptifine_Click(object sender, RoutedEventArgs e)
    {
        var picker = new Microsoft.Win32.OpenFileDialog { Title = "Escolha o instalador do OptiFine", Filter = "OptiFine (*.jar)|*.jar" };
        if (picker.ShowDialog(window) != true) return;
        OptifineRelease release;
        try { release = OptifineService.ParseFileName(System.IO.Path.GetFileName(picker.FileName)); }
        catch (System.IO.InvalidDataException ex) { LoaderStatus.Text = ex.Message; return; }
        window.CloseOverlay();
        var version = all.FirstOrDefault(x => x.Id == release.Minecraft) ?? new GameVersion(release.Minecraft, "release", DateTimeOffset.Now);
        await launcher.CreateAsync("OptiFine " + release.Minecraft, version, Loader.OptiFine, release, picker.FileName);
    }

    private void Name_Changed(object sender, TextChangedEventArgs e) { if (!naming) nameIsMine = NameBox.Text.Trim().Length > 0; }
    private void Cancel_Click(object sender, RoutedEventArgs e) => window.CloseOverlay();

    private async void Create_Click(object sender, RoutedEventArgs e)
    {
        if (Version is not { } version) return;
        string name = NameBox.Text.Trim().Length > 0 ? NameBox.Text.Trim() : "Minecraft " + version.Id;
        var edition = Optifine.SelectedItem as OptifineRelease;
        window.CloseOverlay();
        if (change != null) { await launcher.ChangeVersionAsync(change, version, loader, edition); return; }
        if (await launcher.CreateAsync(name, version, loader, edition) is { } made && modpack) window.OpenInstallation(made);
    }
}
