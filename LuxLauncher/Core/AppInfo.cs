namespace LuxLauncher.Core;

internal static class AppInfo
{
    internal const string Name = "LuxLauncher";
    internal const string Version = "2.1.0";
    internal const string Repository = "https://github.com/zmalux/LuxLauncher";
    internal const string UserAgent = Name + "/" + Version + " (+" + Repository + ")";

    /// <summary>Public ID of the Minecraft application on Discord, so profiles show the game itself with its own icon.</summary>
    internal const string DiscordApplicationId = "356875570916753438";
}
