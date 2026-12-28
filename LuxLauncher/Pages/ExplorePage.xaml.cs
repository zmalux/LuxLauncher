using System.Collections.ObjectModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Input;
using LuxLauncher.Core;

namespace LuxLauncher.Pages;

public partial class ExplorePage : UserControl
{
    private readonly Launcher launcher;
    private CatalogKind kind = CatalogKind.Mod;
    private CancellationTokenSource? search;
    private readonly ObservableCollection<CatalogItem> results = [];
    private HashSet<string> installed = [];
    private bool filling, more, loadingMore;

    internal ExplorePage(Launcher launcher)
    {
        this.launcher = launcher;
        filling = true;
        InitializeComponent();
        CatalogSource[] sources = launcher.CurseForge == null ? [launcher.Modrinth] : [launcher.Modrinth, launcher.CurseForge];
        SourceBox.ItemsSource = sources.Select(x => new SourceChoice(x.Name, x)).ToArray();
        SourceBox.SelectedIndex = 0;
        SourceBox.Visibility = sources.Length > 1 ? Visibility.Visible : Visibility.Collapsed;
        filling = false;
        launcher.Changed += RefreshTargets;
        RefreshTargets();
        Loaded += async (_, _) => { if (search == null) await SearchAsync(); else await MarkInstalledAsync(); };
        Results.ItemsSource = results;
    }

    /// <summary>Opens ready to add content to this installation.</summary>
    internal async void Fill(Installation item)
    {
        launcher.Select(item);
        filling = true;
        kind = item.RunsMods ? CatalogKind.Mod : CatalogKind.ResourcePack;
        Kinds.Children.Cast<RadioButton>().First(x => (string)x.Tag == kind.ToString()).IsChecked = true;
        RefreshTargets();
        filling = true;
        Target.SelectedItem = item;
        filling = false;
        await SearchAsync();
    }

    private sealed record SourceChoice(string Name, CatalogSource Source);
    private CatalogSource Source => ((SourceChoice)SourceBox.SelectedItem).Source;

    /// <summary>Mods only go where a loader can run them.</summary>
    private void RefreshTargets()
    {
        filling = true;
        var before = Target.SelectedItem as Installation;
        var choices = launcher.Installations.Recent.Where(x => kind != CatalogKind.Mod || x.RunsMods).ToArray();
        Target.ItemsSource = choices;
        Target.SelectedItem = choices.FirstOrDefault(x => x == before) ?? choices.FirstOrDefault(x => x == launcher.Selected) ?? choices.FirstOrDefault();
        TargetPanel.Visibility = kind == CatalogKind.Modpack || choices.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        WorldKind.Visibility = Source is CurseForgeSource ? Visibility.Visible : Visibility.Collapsed;
        filling = false;
    }

    private async void Kind_Checked(object sender, RoutedEventArgs e)
    {
        if (filling) return;
        kind = Enum.Parse<CatalogKind>((string)((RadioButton)sender).Tag);
        RefreshTargets();
        await SearchAsync();
    }

    private async void Filter_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (filling) return;
        if (sender == SourceBox)
        {
            if (kind == CatalogKind.World && Source is not CurseForgeSource) { ((RadioButton)Kinds.Children[0]).IsChecked = true; return; }
            RefreshTargets();
        }
        await SearchAsync();
    }

    private async void Search_Click(object sender, RoutedEventArgs e) => await SearchAsync();
    private async void Query_KeyDown(object sender, KeyEventArgs e) { if (e.Key == Key.Enter) await SearchAsync(); }

    private Installation? Into => kind == CatalogKind.Modpack ? null : Target.SelectedItem as Installation;

    private Task<IReadOnlyList<CatalogItem>> AskAsync(int skip, CancellationToken token) =>
        Source.SearchAsync(Query.Text, kind, Into?.Minecraft, Into?.Loader, (CatalogSort)Sort.SelectedIndex, skip, token);

    private async Task SearchAsync()
    {
        search?.Cancel();
        var current = search = new CancellationTokenSource();
        var target = Into;
        Status.Text = "Buscando...";
        try
        {
            var found = await AskAsync(0, current.Token);
            if (current != search) return;
            results.Clear();
            foreach (var item in found) results.Add(item);
            more = found.Count == CatalogSource.PageSize;
            if (found.Count > 0) Results.ScrollIntoView(found[0]);
            Status.Text = found.Count == 0 ? "Nada encontrado" + (target == null ? "." : $" para {target.Name}. Tente outro nome ou outra instalação.")
                : kind == CatalogKind.Modpack ? "Cada modpack vira uma instalação separada, com os próprios mundos."
                : target == null ? "Crie uma instalação com Fabric, Forge, NeoForge ou Quilt para usar mods."
                : $"Mostrando o que funciona em {target.Name}, Minecraft {target.Minecraft}.";
            await MarkInstalledAsync();
        }
        catch (OperationCanceledException) when (current.IsCancellationRequested) { }
        catch (Exception ex) when (ex is not OutOfMemoryException) { if (current == search) Status.Text = "A busca falhou. " + Launcher.Explain(ex); }
    }

    /// <summary>The next page comes when the end of the list gets near.</summary>
    private async void Results_ScrollChanged(object sender, ScrollChangedEventArgs e)
    {
        if (!more || loadingMore || search is not { } current || e.VerticalOffset + e.ViewportHeight < e.ExtentHeight - 600) return;
        loadingMore = true;
        try
        {
            var found = await AskAsync(results.Count, current.Token);
            if (current != search) return;
            more = found.Count == CatalogSource.PageSize;
            var shown = results.Select(x => x.Id).ToHashSet();
            foreach (var item in found.Where(x => shown.Add(x.Id))) results.Add(item with { IsInstalled = installed.Contains(item.Id) });
        }
        catch (Exception ex) when (ex is not OutOfMemoryException) { more = false; }
        finally { loadingMore = false; }
    }

    private async Task MarkInstalledAsync()
    {
        var target = Into;
        installed = [];
        if (target != null)
            try
            {
                var content = InstallationFiles.Content(target);
                await launcher.Content.DescribeAsync(content, CancellationToken.None);
                if (target != Into) return;
                installed = [.. content.Select(x => x.Known?.ProjectId).OfType<string>()];
            }
            catch (Exception ex) when (ex is not OutOfMemoryException) { return; } // Installing still works without the marks.
        for (int i = 0; i < results.Count; i++)
            if (results[i].IsInstalled != installed.Contains(results[i].Id)) results[i] = results[i] with { IsInstalled = !results[i].IsInstalled };
    }

    private async void Install_Click(object sender, RoutedEventArgs e)
    {
        var item = (CatalogItem)((Button)sender).DataContext;
        var source = Source;
        if (item.Kind == CatalogKind.Modpack)
        {
            await launcher.RunJobAsync(async (progress, token) =>
            {
                launcher.Select(await launcher.Modpacks.InstallAsync(source, item, null, progress, token));
                launcher.Notify(new($"{item.Name} está pronto para jogar."));
            });
            return;
        }
        if (Target.SelectedItem is not Installation target) { launcher.Notify(new("Crie primeiro uma instalação com Fabric, Forge, NeoForge ou Quilt.", true)); return; }
        await launcher.RunJobAsync(async (progress, token) =>
        {
            int added = await source.InstallAsync(item, target, progress, token);
            launcher.Notify(new(added == 0 ? $"{item.Name} já estava em {target.Name}." : added == 1 ? $"{item.Name} instalado em {target.Name}."
                : $"{item.Name} instalado em {target.Name}, com {added - 1} mod(s) de que ele precisa."));
        });
        await MarkInstalledAsync();
    }

    private void Open_Click(object sender, RoutedEventArgs e) => launcher.OpenPath(((CatalogItem)((Hyperlink)sender).DataContext).PageUrl);
}
