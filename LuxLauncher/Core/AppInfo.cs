namespace LuxLauncher.Core;

internal static class AppInfo
{
    internal const string Name = "LuxLauncher";
    internal const string Version = "2.0.1";
    internal const string Repository = "https://github.com/zmalux/LuxLauncher";
    internal const string UserAgent = Name + "/" + Version + " (+" + Repository + ")";

    /// <summary>
    /// Public Application ID from https://discord.com/developers/applications.
    /// While it is empty, the Settings page asks for one.
    /// </summary>
    internal const string DiscordApplicationId = "";

    /// <summary>Discord loads this picture itself, so no art asset has to be uploaded.</summary>
    internal const string DiscordImage = "https://raw.githubusercontent.com/zmalux/LuxLauncher/main/docs/icon-512.png";
}
