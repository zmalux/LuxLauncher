using System.Windows;
using System.Windows.Controls;

namespace LuxLauncher.Pages;

public partial class ConfirmDialog : UserControl
{
    private readonly MainWindow window;
    private readonly Action accepted;

    internal ConfirmDialog(MainWindow window, string title, string message, string accept, Action accepted)
    {
        (this.window, this.accepted) = (window, accepted);
        InitializeComponent();
        (Heading.Text, Message.Text, Accept.Content) = (title, message, accept);
    }

    private void Cancel_Click(object sender, RoutedEventArgs e) => window.CloseOverlay();
    private void Accept_Click(object sender, RoutedEventArgs e) { window.CloseOverlay(); accepted(); }
}
