namespace LuxLauncher.Core;

internal static class AppInfo
{
    internal const string Name = "LuxLauncher";
    /// <summary>The number in LuxLauncher.csproj, which also makes GitHub publish a new version.</summary>
    internal static string Version { get; } = typeof(AppInfo).Assembly.GetName().Version!.ToString(3);
    internal const string Repository = "https://github.com/zmalux/LuxLauncher";
    internal static string UserAgent => Name + "/" + Version + " (+" + Repository + ")";

    /// <summary>Public ID of the Minecraft application on Discord, so profiles show the game itself with its own icon.</summary>
    internal const string DiscordApplicationId = "356875570916753438";
}
