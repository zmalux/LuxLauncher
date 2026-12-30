using System.IO;
using System.Windows;
using System.Windows.Controls;
using LuxLauncher.Core;
using Microsoft.Win32;

namespace LuxLauncher.Pages;

/// <summary>Everything of one installation: what it has, its worlds, pictures, logs and options.</summary>
public partial class InstallationPage : UserControl
{
    private readonly Launcher launcher;
    private readonly MainWindow window;
    private readonly Installation item;
    private IReadOnlyList<ContentItem> content = [];
    private CancellationTokenSource? reading;
    private bool filling = true, wasBusy;

    internal InstallationPage(Launcher launcher, MainWindow window, Installation item)
    {
        (this.launcher, this.window, this.item) = (launcher, window, item);
        InitializeComponent();
        Memory.Maximum = Math.Max(2048, (SystemMemory.TotalMb - 2048) / 512 * 512);
        Picture.Item = item;
        NameBox.Text = item.Name;
        Jvm.Text = item.JvmArguments ?? "";
        filling = false;
        Export.Visibility = item.Loader == Loader.OptiFine || item.IsRust ? Visibility.Collapsed : Visibility.Visible;
        Loaded += (_, _) => { launcher.Changed += Refresh; Refresh(); ReadContent(); };
        Unloaded += (_, _) => { launcher.Changed -= Refresh; reading?.Cancel(); };
        ContentTab.IsChecked = true;
    }

    private void Refresh()
    {
        if (!launcher.Installations.Items.Contains(item)) { window.GoToInstallations(); return; }
        Heading.Text = item.Name;
        Info.Text = string.Join("    ", new[] { item.Subtitle, item.LastPlayedText, item.TimePlayedText }.Where(x => x.Length > 0));
        Play.IsEnabled = !launcher.IsBusy && launcher.Running == null;
        Picture.InvalidateVisual();
        NoPicture.Visibility = File.Exists(item.PicturePath) ? Visibility.Visible : Visibility.Collapsed;
        // The Rust game uses neither Java nor its memory.
        JavaCard.Visibility = item.IsRust ? Visibility.Collapsed : Visibility.Visible;
        VersionText.Text = item.LoaderText + " " + item.Minecraft;
        filling = true;
        OwnMemory.IsChecked = item.MaximumRamMb != null;
        MemoryPanel.Visibility = item.MaximumRamMb != null ? Visibility.Visible : Visibility.Collapsed;
        Memory.Value = item.MaximumRamMb ?? launcher.Settings.MaximumRamMb;
        MemoryText.Text = $"{Memory.Value / 1024:0.#} GB";
        filling = false;
        // A finished download may have changed the files.
        if (wasBusy && !launcher.IsBusy) ReadContent();
        wasBusy = launcher.IsBusy;
    }

    private void Tab_Checked(object sender, RoutedEventArgs e)
    {
        foreach (var (tab, panel) in new (RadioButton, FrameworkElement)[] { (ContentTab, ContentPanel), (WorldsTab, WorldsPanel), (PicturesTab, PicturesPanel), (LogsTab, LogsPanel), (OptionsTab, OptionsPanel) })
            panel.Visibility = tab == sender ? Visibility.Visible : Visibility.Collapsed;
        if (sender == WorldsTab) ShowWorlds();
        if (sender == PicturesTab)
        {
            var pictures = InstallationFiles.Pictures(item);
            PictureList.ItemsSource = pictures.Take(60);
            PicturesStatus.Text = pictures.Count == 0 ? "Nenhuma captura ainda. No jogo, aperte F2." : pictures.Count > 60 ? $"As 60 mais novas de {pictures.Count}." : "Clique para abrir.";
        }
        if (sender == LogsTab)
        {
            LogBox.ItemsSource = InstallationFiles.Logs(item);
            LogBox.SelectedIndex = LogBox.Items.Count > 0 ? 0 : -1;
            if (LogBox.Items.Count == 0) LogText.Text = "Os registros aparecem depois que você jogar.";
        }
    }

    internal void Show(string tab) => ((RadioButton)FindName(tab + "Tab")).IsChecked = true;

    // Content

    /// <summary>Shows the files at once, then their names and pictures, then what has a newer edition.</summary>
    private async void ReadContent()
    {
        reading?.Cancel();
        var current = reading = new CancellationTokenSource();
        content = InstallationFiles.Content(item);
        ShowContent();
        try
        {
            await launcher.Content.DescribeAsync(content, current.Token);
            if (current != reading) return;
            ShowContent();
            await launcher.Content.FindUpdatesAsync(content, item, current.Token);
            if (current == reading) ShowContent();
        }
        catch (OperationCanceledException) when (current.IsCancellationRequested) { }
        catch (Exception ex) when (ex is not OutOfMemoryException) { if (current == reading) ContentStatus.Text = "Sem conexão com o Modrinth: aparecem só os nomes dos arquivos."; }
    }

    private void ShowContent()
    {
        ContentList.ItemsSource = content.Where(x => x.Title.Contains(Filter.Text.Trim(), StringComparison.CurrentCultureIgnoreCase)).ToArray();
        int updates = content.Count(x => x.Update != null);
        UpdateAll.Visibility = updates > 0 ? Visibility.Visible : Visibility.Collapsed;
        UpdateAll.Content = $"Atualizar tudo ({updates})";
        ContentStatus.Text = content.Count == 0 ? (item.RunsMods ? "Nada aqui ainda. Adicione mods, texturas e shaders do Modrinth ou solte arquivos do seu PC." : "Nada aqui ainda. Esta instalação aceita texturas e shaders. Para usar mods, mude a versão em Opções.")
            : content.Count == 1 ? "1 arquivo" : content.Count + " arquivos";
    }

    private static T Row<T>(object sender) => (T)((FrameworkElement)sender).DataContext;

    /// <summary>File changes fail while the game is open; the player sees why.</summary>
    private bool Change(Action action)
    {
        try { action(); return true; }
        catch (OperationCanceledException) { return false; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { launcher.Notify(new("Não foi possível mudar o arquivo. Feche o jogo e tente de novo.", true)); return false; }
        finally { launcher.RaiseChanged(); }
    }

    private void Filter_Changed(object sender, TextChangedEventArgs e) => ShowContent();
    private void Switch_Click(object sender, RoutedEventArgs e) { Change(() => InstallationFiles.Switch(Row<ContentItem>(sender))); ReadContent(); }
    private void RemoveContent_Click(object sender, RoutedEventArgs e) { Change(() => InstallationFiles.Recycle(Row<ContentItem>(sender).Path)); ReadContent(); }
    private void AddContent_Click(object sender, RoutedEventArgs e) => window.GoToExplore(item);
    private async void Update_Click(object sender, RoutedEventArgs e) => await UpdateAsync([Row<ContentItem>(sender)]);
    private async void UpdateAll_Click(object sender, RoutedEventArgs e) => await UpdateAsync([.. content.Where(x => x.Update != null)]);

    private async Task UpdateAsync(ContentItem[] items)
    {
        if (launcher.Running == item) { launcher.Notify(new("Feche o jogo antes de atualizar os mods.", true)); return; }
        if (await launcher.RunJobAsync(async (progress, token) => { foreach (var one in items) await ContentService.UpdateAsync(one, progress, token); }))
            launcher.Notify(new(items.Length == 1 ? $"{items[0].Title} atualizado." : $"{items.Length} arquivos atualizados."));
    }

    private void AddFiles_Click(object sender, RoutedEventArgs e)
    {
        var picker = new OpenFileDialog { Title = "Adicionar conteúdo", Filter = "Mods, texturas e shaders (*.jar, *.zip)|*.jar;*.zip", Multiselect = true };
        if (picker.ShowDialog(window) == true) AddFiles(picker.FileNames);
    }

    private void Files_Drop(object sender, DragEventArgs e) { if (e.Data.GetData(DataFormats.FileDrop) is string[] files) AddFiles(files); }

    private void AddFiles(string[] files)
    {
        int added = 0;
        if (Change(() => added = InstallationFiles.Add(item, files)))
            launcher.Notify(new(added == 0 ? "Nenhum arquivo novo. São aceitos mods .jar, texturas e shaders .zip que ainda não estejam aqui." : added == 1 ? "1 arquivo adicionado." : added + " arquivos adicionados.", added == 0));
        ContentTab.IsChecked = true;
        ReadContent();
    }

    // Worlds and pictures

    private void ShowWorlds()
    {
        var worlds = InstallationFiles.Worlds(item);
        WorldList.ItemsSource = worlds;
        BackupAll.IsEnabled = worlds.Count > 0;
        WorldsStatus.Text = worlds.Count == 0 ? "Nenhum mundo ainda." : worlds.Count == 1 ? "1 mundo" : worlds.Count + " mundos";
    }

    private async void BackupAll_Click(object sender, RoutedEventArgs e) => await BackupAsync(null);
    private async void Backup_Click(object sender, RoutedEventArgs e) => await BackupAsync(Row<InstallationFiles.World>(sender));
    private void OpenWorld_Click(object sender, RoutedEventArgs e) => launcher.OpenPath(Row<InstallationFiles.World>(sender).Path);

    private async Task BackupAsync(InstallationFiles.World? world)
    {
        var picker = new SaveFileDialog { Title = "Onde guardar o backup", Filter = "Arquivo ZIP (*.zip)|*.zip", FileName = $"{world?.Name ?? item.Id + "-mundos"}-{DateTime.Now:yyyy-MM-dd}.zip" };
        if (picker.ShowDialog(window) != true) return;
        if (await launcher.RunJobAsync((progress, token) => InstallationFiles.BackupWorldsAsync(item, world?.Path, picker.FileName, progress, token))) launcher.Notify(new("Backup pronto."));
    }

    private void RemoveWorld_Click(object sender, RoutedEventArgs e)
    {
        var world = Row<InstallationFiles.World>(sender);
        window.ShowOverlay(new ConfirmDialog(window, $"Remover o mundo {world.Name}?", "Ele vai para a Lixeira do Windows.", "Remover", () => { Change(() => InstallationFiles.Recycle(world.Path)); ShowWorlds(); }));
    }

    private void OpenPicture_Click(object sender, RoutedEventArgs e) => launcher.OpenPath(Row<string>(sender));
    private void PicturesFolder_Click(object sender, RoutedEventArgs e) => OpenFolder("screenshots");
    private void Folder_Click(object sender, RoutedEventArgs e) => OpenFolder("");

    private void OpenFolder(string name)
    {
        string folder = Path.Combine(item.Directory, name);
        Directory.CreateDirectory(folder);
        launcher.OpenPath(folder);
    }

    // Logs

    private async void Log_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (LogBox.SelectedItem is not InstallationFiles.Log log) return;
        try { LogText.Text = await InstallationFiles.ReadEndAsync(log.Path); }
        catch (IOException) { LogText.Text = "Este registro não pôde ser lido."; }
        LogText.UpdateLayout();
        LogText.ScrollToEnd();
    }

    private void OpenLog_Click(object sender, RoutedEventArgs e) { if (LogBox.SelectedItem is InstallationFiles.Log log) launcher.OpenPath(log.Path); }

    private void CopyLog_Click(object sender, RoutedEventArgs e)
    {
        try { Clipboard.SetDataObject(LogText.Text); launcher.Notify(new("Registro copiado, sem os seus tokens.")); }
        catch (System.Runtime.InteropServices.COMException) { launcher.Notify(new("Outro programa está usando a área de transferência. Tente de novo.", true)); }
    }

    // Options

    private void Rename_Click(object sender, RoutedEventArgs e)
    {
        if (NameBox.Text.Trim().Length == 0) return;
        item.Name = NameBox.Text.Trim();
        launcher.Installations.Save();
    }

    private void Picture_Click(object sender, RoutedEventArgs e)
    {
        var picker = new OpenFileDialog { Title = "Imagem da instalação", Filter = "Imagens (*.png, *.jpg, *.webp)|*.png;*.jpg;*.jpeg;*.webp" };
        if (picker.ShowDialog(window) != true) return;
        try { InstallationPicture.Save(item, File.ReadAllBytes(picker.FileName)); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { launcher.Notify(new(ex.Message, true)); }
        launcher.RaiseChanged();
    }

    private void NoPicture_Click(object sender, RoutedEventArgs e) => Change(() => File.Delete(item.PicturePath));

    private void Memory_Click(object sender, RoutedEventArgs e) => SaveMemory(OwnMemory.IsChecked == true ? (int)Memory.Value : null);
    private void Memory_ValueChanged(object sender, RoutedPropertyChangedEventArgs<double> e) { if (!filling && item.MaximumRamMb != null) SaveMemory((int)Memory.Value); }
    private void SaveMemory(int? memory) { item.MaximumRamMb = memory; launcher.Installations.Save(); }

    private void Jvm_LostFocus(object sender, RoutedEventArgs e)
    {
        string? typed = Jvm.Text.Trim() is { Length: > 0 } text ? text : null;
        if (typed == item.JvmArguments) return;
        item.JvmArguments = typed;
        launcher.Installations.Save();
    }

    private void Version_Click(object sender, RoutedEventArgs e)
    {
        if (launcher.Running == item) launcher.Notify(new("Feche o jogo antes de mudar a versão.", true));
        else window.ShowOverlay(new NewInstallationDialog(launcher, window, change: item));
    }

    private async void Duplicate_Click(object sender, RoutedEventArgs e) => await launcher.DuplicateAsync(item);
    private void Export_Click(object sender, RoutedEventArgs e) => window.ShowOverlay(new ExportDialog(launcher, window, item));
    private async void Play_Click(object sender, RoutedEventArgs e) => await launcher.PlayAsync(item);
    private void Back_Click(object sender, RoutedEventArgs e) => window.GoToInstallations();

    private void Remove_Click(object sender, RoutedEventArgs e)
    {
        if (item == launcher.Running) { launcher.Notify(new("Feche o jogo antes de remover esta instalação.", true)); return; }
        string worlds = item.WorldCount switch { 0 => "", 1 => " O mundo dela vai junto.", var n => $" Os {n} mundos dela vão juntos." };
        window.ShowOverlay(new ConfirmDialog(window, $"Remover {item.Name}?", "A pasta da instalação vai para a Lixeira do Windows." + worlds, "Remover", () => Change(() => launcher.Installations.Remove(item))));
    }
}
