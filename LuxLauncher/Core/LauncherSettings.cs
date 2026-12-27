using System.IO;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace LuxLauncher.Core;

public enum WhilePlaying { Minimize, KeepOpen, Hide }

public sealed class LauncherSettings
{
    public string Nickname { get; set; } = "LuxPlayer";
    /// <summary>Identifier of the chosen Microsoft account, or null for the offline nickname.</summary>
    public string? AccountId { get; set; }
    public string? InstallationId { get; set; }
    public int MaximumRamMb { get; set; } = SystemMemory.SuggestedMb;
    public string JvmArguments { get; set; } = "";
    public int ScreenWidth { get; set; } = 1280;
    public int ScreenHeight { get; set; } = 720;
    public bool FullScreen { get; set; }
    public WhilePlaying WhilePlaying { get; set; } = WhilePlaying.Minimize;
    public bool DiscordPresence { get; set; } = true;
    public string DiscordApplicationId { get; set; } = "";
    /// <summary>Null follows the animation setting of Windows.</summary>
    public bool? AnimateScene { get; set; }
    public bool LegacyImportAnswered { get; set; }

    private static readonly JsonSerializerOptions Options = new() { WriteIndented = true };

    internal static LauncherSettings Load()
    {
        try
        {
            if (File.Exists(AppPaths.Settings))
                return JsonSerializer.Deserialize<LauncherSettings>(File.ReadAllText(AppPaths.Settings))?.Normalized() ?? new();
        }
        catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException)
        {
            // Keep the unreadable file for the player and start from the defaults.
            try { File.Copy(AppPaths.Settings, AppPaths.Settings + ".bak", true); } catch (Exception) { }
        }
        return new();
    }

    internal void Save() => AppPaths.WriteAtomically(AppPaths.Settings, JsonSerializer.Serialize(this, Options));

    private LauncherSettings Normalized()
    {
        MaximumRamMb = Math.Clamp(MaximumRamMb, 1024, Math.Max(1024, SystemMemory.TotalMb));
        ScreenWidth = Math.Clamp(ScreenWidth, 640, 7680);
        ScreenHeight = Math.Clamp(ScreenHeight, 360, 4320);
        return this;
    }
}

internal static class SystemMemory
{
    internal static int TotalMb { get; } = ReadTotal();
    internal static int SuggestedMb { get; } = Math.Clamp((int)Math.Round(TotalMb / 4096.0) * 1024, 2048, 8192);

    private static int ReadTotal()
    {
        var status = new MemoryStatus { Length = (uint)Marshal.SizeOf<MemoryStatus>() };
        return GlobalMemoryStatusEx(ref status) ? (int)(status.TotalPhysical / 1048576) : 8192;
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GlobalMemoryStatusEx(ref MemoryStatus status);

    [StructLayout(LayoutKind.Sequential)]
    private struct MemoryStatus
    {
        public uint Length, Load;
        public ulong TotalPhysical, AvailablePhysical, TotalPage, AvailablePage, TotalVirtual, AvailableVirtual, Extended;
    }
}
