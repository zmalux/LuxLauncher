using Velopack;

namespace LuxLauncher;

internal static class Program
{
    [STAThread]
    private static void Main()
    {
        // Answers the installer and the updater first; in a normal start it returns at once.
        VelopackApp.Build().Run();
        var app = new App();
        app.InitializeComponent();
        app.Run();
    }
}
