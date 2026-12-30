using System.IO;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;

namespace LuxLauncher.Core;

public enum Loader { Vanilla, Fabric, Quilt, Forge, NeoForge, OptiFine, Rust }

public sealed class Installation
{
    public string Id { get; set; } = "";
    public string Name { get; set; } = "";
    /// <summary>Folder name inside Minecraft/versions that starts this installation.</summary>
    public string Profile { get; set; } = "";
    public string Minecraft { get; set; } = "";
    public Loader Loader { get; set; }
    /// <summary>release, snapshot, old_beta or old_alpha.</summary>
    public string Channel { get; set; } = "release";
    /// <summary>Moves to the newest release by itself, like "Última versão" in the official launcher.</summary>
    public bool FollowsLatest { get; set; }
    public DateTimeOffset Created { get; set; } = DateTimeOffset.Now;
    public DateTimeOffset? LastPlayed { get; set; }
    public long SecondsPlayed { get; set; }
    /// <summary>Memory only for this installation. Null uses the one in Ajustes.</summary>
    public int? MaximumRamMb { get; set; }
    /// <summary>Java arguments only for this installation. Null uses the ones in Ajustes.</summary>
    public string? JvmArguments { get; set; }

    [JsonIgnore] public string Directory => Path.Combine(AppPaths.Instances, Id);
    internal const string PictureName = "lux-icon.png";
    [JsonIgnore] public string PicturePath => Path.Combine(Directory, PictureName);
    [JsonIgnore] public bool IsRust => Loader == Loader.Rust;
    /// <summary>Always in the list, so it has no page to change or remove it.</summary>
    [JsonIgnore] public bool IsFixed => this == RustService.Main;
    [JsonIgnore] public bool RunsMods => Loader is Loader.Fabric or Loader.Quilt or Loader.Forge or Loader.NeoForge;
    [JsonIgnore] public string LoaderText => Loader switch { Loader.Vanilla => "Vanilla", Loader.Rust => "Em Rust", _ => Loader.ToString() };

    [JsonIgnore] public int ModCount => Count("mods", "*.jar");
    [JsonIgnore] public int WorldCount
    {
        get
        {
            string saves = Path.Combine(Directory, "saves");
            return System.IO.Directory.Exists(saves) ? System.IO.Directory.EnumerateDirectories(saves).Count() : 0;
        }
    }

    private int Count(string folder, string pattern)
    {
        string path = Path.Combine(Directory, folder);
        return System.IO.Directory.Exists(path) ? System.IO.Directory.EnumerateFiles(path, pattern).Count() : 0;
    }

    [JsonIgnore] public string Subtitle
    {
        get
        {
            var parts = new List<string> { IsRust ? "Em Rust, feito a partir do Horizon" : (Loader == Loader.Vanilla ? "Minecraft" : Loader.ToString()) + " " + Minecraft };
            if (IsRust && !IsFixed) parts.Add("para servidores " + Minecraft);
            if (IsRust && !RustService.IsInstalled) parts.Add("instala na primeira vez que você jogar");
            if (Channel != "release") parts.Add(ChannelText.ToLowerInvariant());
            if (RunsMods && ModCount is > 0 and var mods) parts.Add(mods == 1 ? "1 mod" : mods + " mods");
            if (WorldCount is > 0 and var worlds) parts.Add(worlds == 1 ? "1 mundo" : worlds + " mundos");
            return string.Join(", ", parts);
        }
    }

    [JsonIgnore] public string ChannelText => Channel switch
    {
        "snapshot" => "Snapshot", "old_beta" => "Beta antiga", "old_alpha" => "Alpha antiga", _ => "Vanilla"
    };

    [JsonIgnore] public string LastPlayedText
    {
        get
        {
            if (IsFixed) return "";
            if (LastPlayed is not { } when) return "Ainda não jogado";
            int days = (DateTimeOffset.Now.Date - when.LocalDateTime.Date).Days;
            return days switch { <= 0 => "Jogado hoje", 1 => "Jogado ontem", < 30 => $"Jogado há {days} dias", _ => "Jogado em " + when.LocalDateTime.ToString("dd/MM/yyyy") };
        }
    }

    [JsonIgnore] public string TimePlayedText => SecondsPlayed switch
    {
        < 60 => "", < 3600 => $"{SecondsPlayed / 60} min de jogo", _ => $"{SecondsPlayed / 3600} h de jogo"
    };
}

/// <summary>The player's installations. Worlds, mods and options of each one live in its own folder.</summary>
internal sealed class InstallationStore
{
    private static readonly JsonSerializerOptions Options = new() { WriteIndented = true, Converters = { new JsonStringEnumConverter() } };
    private readonly List<Installation> items;

    internal InstallationStore()
    {
        items = Load();
        // Until 2.2.0 this one was always in the list. Who played it keeps its worlds.
        const string Old = "rust-26.3";
        if (Directory.Exists(Path.Combine(AppPaths.Instances, Old)) && items.All(x => x.Id != Old))
            items.Add(new Installation { Id = Old, Name = "Minecraft 26.3 em Rust", Profile = "26.3", Minecraft = "26.3", Loader = Loader.Rust });
    }

    internal event Action? Changed;
    internal IReadOnlyList<Installation> Items => items;
    internal IEnumerable<Installation> Recent => items.OrderByDescending(x => x.LastPlayed ?? x.Created);

    private static List<Installation> Load()
    {
        try
        {
            if (File.Exists(AppPaths.Installations))
                return JsonSerializer.Deserialize<List<Installation>>(File.ReadAllText(AppPaths.Installations), Options)?
                    .Where(x => IsSafeId(x.Id) && x.Id != RustService.Main.Id).ToList() ?? [];
        }
        catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException)
        {
            try { File.Copy(AppPaths.Installations, AppPaths.Installations + ".bak", true); } catch (Exception) { }
        }
        return [];
    }

    internal void Save()
    {
        AppPaths.WriteAtomically(AppPaths.Installations, JsonSerializer.Serialize(items, Options));
        Changed?.Invoke();
    }

    internal Installation Add(string name, string profile, string minecraft, Loader loader, string channel = "release")
    {
        var item = new Installation { Id = NewId(name), Name = name.Trim(), Profile = profile, Minecraft = minecraft, Loader = loader, Channel = channel };
        Directory.CreateDirectory(item.Directory);
        items.Add(item);
        Save();
        return item;
    }

    /// <summary>Gives a new player something to play, and keeps "Última versão" on the newest release.</summary>
    internal void FollowLatest(string release)
    {
        if (items.Count == 0) Add("Última versão", release, release, Loader.Vanilla).FollowsLatest = true;
        foreach (var item in items.Where(x => x.FollowsLatest)) item.Profile = item.Minecraft = release;
        Save();
    }

    /// <summary>Takes the installation off the list and sends its folder to the Recycle Bin.</summary>
    internal void Remove(Installation item)
    {
        if (Directory.Exists(item.Directory))
            Microsoft.VisualBasic.FileIO.FileSystem.DeleteDirectory(item.Directory,
                Microsoft.VisualBasic.FileIO.UIOption.OnlyErrorDialogs, Microsoft.VisualBasic.FileIO.RecycleOption.SendToRecycleBin);
        items.Remove(item);
        Save();
    }

    private string NewId(string name)
    {
        string safe = Regex.Replace(name.Trim(), @"[^A-Za-z0-9._-]+", "-").Trim('-', '.');
        if (safe.Length == 0) safe = "instalacao";
        safe = safe[..Math.Min(safe.Length, 48)].TrimEnd('.');
        string id = safe;
        for (int n = 2; items.Any(x => x.Id.Equals(id, StringComparison.OrdinalIgnoreCase)) || Directory.Exists(Path.Combine(AppPaths.Instances, id)); n++)
            id = safe + "-" + n;
        return id;
    }

    /// <summary>Registers a folder that already exists, such as one brought from KoshLauncher.</summary>
    internal bool Adopt(string id, string profile)
    {
        if (!IsSafeId(id) || items.Any(x => x.Id.Equals(id, StringComparison.OrdinalIgnoreCase))) return false;
        var (minecraft, loader) = ProfileName.Describe(profile);
        items.Add(new Installation { Id = id, Name = ProfileName.Friendly(profile), Profile = profile, Minecraft = minecraft, Loader = loader });
        Directory.CreateDirectory(Path.Combine(AppPaths.Instances, id));
        return true;
    }

    private static bool IsSafeId(string id) =>
        !string.IsNullOrWhiteSpace(id) && id is not ("." or "..") && id.IndexOfAny(Path.GetInvalidFileNameChars()) < 0;
}

internal static class ProfileName
{
    internal static (string Minecraft, Loader Loader) Describe(string profile)
    {
        string lower = profile.ToLowerInvariant();
        Loader loader = lower.Contains("neoforge") ? Loader.NeoForge : lower.Contains("forge") ? Loader.Forge
            : lower.Contains("quilt") ? Loader.Quilt : lower.Contains("fabric") ? Loader.Fabric
            : lower.Contains("optifine") ? Loader.OptiFine : Loader.Vanilla;
        // fabric-loader-0.16.0-1.20.1 ends with the game version; 1.20.1-forge-47.4.0 starts with it.
        var matches = Regex.Matches(profile, @"(?<![\d.])(?:1\.\d+(?:\.\d+)?|2\d\.\d+(?:\.\d+)?)(?![\d.])");
        string minecraft = matches.Count == 0 ? profile
            : loader is Loader.Fabric or Loader.Quilt || lower.StartsWith("kosh-") ? matches[^1].Value : matches[0].Value;
        return (minecraft, loader);
    }

    /// <summary>The loader's own version, as modpacks write it.</summary>
    internal static string? Edition(string profile, string minecraft)
    {
        string game = Regex.Escape(minecraft);
        // fabric-loader-0.16.0-1.20.1, 1.20.1-forge-47.4.0, 1.8.9-forge1.8.9-11.15.1.2318-1.8.9, neoforge-21.1.269
        var match = Regex.Match(profile, $@"^(?:fabric|quilt)-loader-(.+)-{game}$|^neoforge-(.+)$|(?i:forge)-?(?:{game}-)?(\d[\d.]*)");
        return match.Success ? match.Groups.Cast<Group>().Skip(1).First(x => x.Success).Value : null;
    }

    internal static string Friendly(string profile)
    {
        var (minecraft, loader) = Describe(profile);
        if (profile.StartsWith("Kosh-", StringComparison.OrdinalIgnoreCase))
            return profile[5..].Replace("-" + minecraft, "").Replace('-', ' ');
        return loader == Loader.Vanilla ? minecraft : loader + " " + minecraft;
    }
}
