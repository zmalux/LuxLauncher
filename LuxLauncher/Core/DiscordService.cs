using DiscordRPC;

namespace LuxLauncher.Core;

/// <summary>Shows on Discord what is being played. Stays quiet when Discord is closed or there is no Application ID.</summary>
internal sealed class DiscordService(LauncherSettings settings) : IDisposable
{
    private DiscordRpcClient? client;
    private RichPresence presence = Menu();

    internal static bool IsValidId(string id) => id.Length is >= 17 and <= 20 && id.All(char.IsAsciiDigit);
    internal string ApplicationId => settings.DiscordApplicationId.Length > 0 ? settings.DiscordApplicationId : AppInfo.DiscordApplicationId;
    internal string? User { get; private set; }
    internal event Action? Changed;

    /// <summary>Applies the settings again: connects, reconnects with another ID, or disconnects.</summary>
    internal void Refresh()
    {
        bool wanted = settings.DiscordPresence && IsValidId(ApplicationId);
        if (client != null && (!wanted || client.ApplicationID != ApplicationId)) Disconnect();
        if (wanted && client == null)
        {
            client = new DiscordRpcClient(ApplicationId);
            client.OnReady += (_, ready) => { User = ready.User.Username; Changed?.Invoke(); };
            client.OnClose += (_, _) => { User = null; Changed?.Invoke(); };
            client.Initialize();
            client.SetPresence(presence);
        }
        Changed?.Invoke();
    }

    internal void ShowMenu() => Show(Menu());
    internal void ShowPlaying(Installation item) => Show(Playing(item, DateTime.UtcNow));

    private void Show(RichPresence next)
    {
        presence = next;
        client?.SetPresence(next);
    }

    private static Assets Art(string text) => new() { LargeImageKey = AppInfo.DiscordImage, LargeImageText = text };
    private static Button[] Links() => [new Button { Label = "Conhecer o LuxLauncher", Url = AppInfo.Repository }];

    private static RichPresence Menu() => new() { Details = "No launcher", State = "Escolhendo o que jogar", Assets = Art("LuxLauncher"), Buttons = Links() };

    internal static RichPresence Playing(Installation item, DateTime since) => new()
    {
        Details = "Minecraft " + item.Minecraft,
        State = item.Loader switch
        {
            Loader.Horizon => item.Name + ", em Rust",
            Loader.Vanilla => item.ChannelText,
            _ => item.RunsMods && item.ModCount > 0 ? $"{item.Loader} com {item.ModCount} mods" : item.Loader.ToString()
        },
        Timestamps = new Timestamps(since),
        Assets = Art("LuxLauncher"),
        Buttons = Links()
    };

    private void Disconnect()
    {
        client?.Dispose();
        client = null;
        User = null;
    }

    public void Dispose() => Disconnect();
}
