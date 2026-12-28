using DiscordRPC;

namespace LuxLauncher.Core;

/// <summary>Shows Minecraft on the player's Discord profile while a game is open. Stays quiet when Discord is closed.</summary>
internal sealed class DiscordService(LauncherSettings settings) : IDisposable
{
    private DiscordRpcClient? client;
    private RichPresence? presence;

    /// <summary>Which Discord to talk to; -1 finds it. The tests answer on a number of their own.</summary>
    internal int Pipe { get; init; } = -1;
    internal string? User { get; private set; }
    internal event Action? Changed;

    /// <summary>Applies the setting again: connects or disconnects.</summary>
    internal void Refresh()
    {
        if (client != null && !settings.DiscordPresence) Disconnect();
        if (client == null && settings.DiscordPresence)
        {
            client = new DiscordRpcClient(AppInfo.DiscordApplicationId, Pipe);
            client.OnReady += (_, ready) => { User = ready.User.Username; Changed?.Invoke(); };
            client.OnClose += (_, _) => { User = null; Changed?.Invoke(); };
            client.Initialize();
            if (presence != null) client.SetPresence(presence);
        }
        Changed?.Invoke();
    }

    /// <summary>The profile says Minecraft, so it shows nothing until a game is really open.</summary>
    internal void ShowNothing()
    {
        presence = null;
        client?.ClearPresence();
    }

    internal void ShowPlaying(Installation item)
    {
        presence = Playing(item, DateTime.UtcNow);
        client?.SetPresence(presence);
    }

    internal static RichPresence Playing(Installation item, DateTime since) => new()
    {
        Details = "Minecraft " + item.Minecraft,
        State = item.Loader switch
        {
            Loader.Horizon => "Em Rust",
            Loader.Vanilla => item.ChannelText,
            _ => item.RunsMods && item.ModCount > 0 ? $"{item.Loader}, {(item.ModCount == 1 ? "1 mod" : item.ModCount + " mods")}" : item.Loader.ToString()
        },
        Timestamps = new Timestamps(since)
    };

    private void Disconnect()
    {
        client?.Dispose();
        client = null;
        User = null;
    }

    public void Dispose() => Disconnect();
}
