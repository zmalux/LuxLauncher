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
    private bool filling;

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
        Loaded += async (_, _) => { if (Results.ItemsSource == null) await SearchAsync(); };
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

    private async Task SearchAsync()
    {
        search?.Cancel();
        var current = search = new CancellationTokenSource();
        var target = kind == CatalogKind.Modpack ? null : Target.SelectedItem as Installation;
        Status.Text = "Buscando...";
        try
        {
            var found = await Source.SearchAsync(Query.Text, kind, target?.Minecraft, target?.Loader, current.Token);
            if (current != search) return;
            Results.ItemsSource = found;
            if (found.Count > 0) Results.ScrollIntoView(found[0]);
            Status.Text = found.Count == 0 ? "Nada encontrado" + (target == null ? "." : $" para {target.Name}. Tente outro nome ou outra instalação.")
                : kind == CatalogKind.Modpack ? "Cada modpack vira uma instalação separada, com os próprios mundos."
                : target == null ? "Crie uma instalação com Fabric, Forge, NeoForge ou Quilt para usar mods."
                : $"Mostrando o que funciona em {target.Name}, Minecraft {target.Minecraft}.";
        }
        catch (OperationCanceledException) when (current.IsCancellationRequested) { }
        catch (Exception ex) when (ex is not OutOfMemoryException) { if (current == search) Status.Text = "A busca falhou. " + Launcher.Explain(ex); }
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
    }

    private void Open_Click(object sender, RoutedEventArgs e) => launcher.OpenPath(((CatalogItem)((Hyperlink)sender).DataContext).PageUrl);
}
