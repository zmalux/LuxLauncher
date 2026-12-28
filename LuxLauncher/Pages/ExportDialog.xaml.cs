using System.IO;
using System.Windows;
using System.Windows.Controls;
using LuxLauncher.Core;
using Microsoft.Win32;

namespace LuxLauncher.Pages;

public partial class ExportDialog : UserControl
{
    private readonly Launcher launcher;
    private readonly MainWindow window;
    private readonly Installation item;

    internal ExportDialog(Launcher launcher, MainWindow window, Installation item)
    {
        (this.launcher, this.window, this.item) = (launcher, window, item);
        InitializeComponent();
        NameBox.Text = item.Name;
        foreach (var part in ModpackExport.Parts(item)) Parts.Children.Add(new CheckBox { Content = part.Text, Tag = part.Name, IsChecked = part.Usual, Margin = new Thickness(6, 5, 14, 5) });
        if (Parts.Children.Count > 0) return;
        Nothing.Visibility = Visibility.Visible;
        Save.IsEnabled = false;
    }

    private void Cancel_Click(object sender, RoutedEventArgs e) => window.CloseOverlay();

    private async void Save_Click(object sender, RoutedEventArgs e)
    {
        string name = NameBox.Text.Trim() is { Length: > 0 } typed ? typed : item.Name, version = VersionBox.Text.Trim() is { Length: > 0 } number ? number : "1.0.0";
        string[] parts = [.. Parts.Children.OfType<CheckBox>().Where(x => x.IsChecked == true).Select(x => (string)x.Tag)];
        var picker = new SaveFileDialog { Title = "Salvar modpack", Filter = "Modpack do Modrinth (*.mrpack)|*.mrpack", FileName = string.Concat($"{name} {version}".Split(Path.GetInvalidFileNameChars())) + ".mrpack" };
        if (picker.ShowDialog(window) != true) return;
        window.CloseOverlay();
        PackResult result = new(0, 0);
        if (await launcher.RunJobAsync(async (progress, token) => result = await ModpackExport.SaveAsync(item, new(name, version, Summary.Text.Trim()), parts, picker.FileName, launcher.Content, progress, token)))
            launcher.Notify(new($"Modpack pronto: {result.Linked} arquivos do Modrinth e {result.Inside} guardados dentro dele.", false, "Abrir pasta", () => launcher.OpenPath(Path.GetDirectoryName(picker.FileName)!)));
    }
}
