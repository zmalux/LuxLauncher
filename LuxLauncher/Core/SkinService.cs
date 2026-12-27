using System.Buffers.Binary;
using System.IO;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace LuxLauncher.Core;

internal static class SkinService
{
    internal static BitmapSource Validate(byte[] data)
    {
        ReadOnlySpan<byte> signature = [137, 80, 78, 71, 13, 10, 26, 10];
        if (data.Length is < 33 or > 1024 * 1024 || !data.AsSpan(0, 8).SequenceEqual(signature) || !data.AsSpan(12, 4).SequenceEqual("IHDR"u8))
            throw new InvalidDataException("Escolha uma imagem PNG de skin com até 1 MB.");
        int width = BinaryPrimitives.ReadInt32BigEndian(data.AsSpan(16, 4)), height = BinaryPrimitives.ReadInt32BigEndian(data.AsSpan(20, 4));
        if (width != 64 || height is not (64 or 32)) throw new InvalidDataException("A skin precisa ter 64 × 64 ou 64 × 32 pixels.");
        using var stream = new MemoryStream(data, false);
        var frame = new PngBitmapDecoder(stream, BitmapCreateOptions.PreservePixelFormat, BitmapCacheOption.OnLoad).Frames[0];
        var image = new FormatConvertedBitmap(frame, PixelFormats.Bgra32, null, 0);
        image.Freeze();
        return image;
    }

    /// <summary>The character seen from the front, 16 × 32 pixels, with the outer layer on top.</summary>
    internal static ImageSource DrawFront(BitmapSource skin, bool slim)
    {
        var group = new DrawingGroup();
        RenderOptions.SetBitmapScalingMode(group, BitmapScalingMode.NearestNeighbor);
        int arm = slim ? 3 : 4;
        bool modern = skin.PixelHeight == 64;
        using (var draw = group.Open())
        {
            draw.DrawRectangle(Brushes.Transparent, null, new Rect(0, 0, 16, 32));
            void Part(int x, int y, int w, int h, double left, double top, bool mirror = false)
            {
                var piece = new CroppedBitmap(skin, new Int32Rect(x, y, w, h));
                var area = new Rect(left, top, w, h);
                if (mirror) draw.PushTransform(new ScaleTransform(-1, 1, left + w / 2.0, 0));
                draw.DrawImage(piece, area);
                if (mirror) draw.Pop();
            }
            Part(8, 8, 8, 8, 4, 0);
            Part(20, 20, 8, 12, 4, 8);
            Part(44, 20, arm, 12, 4 - arm, 8);
            Part(4, 20, 4, 12, 4, 20);
            if (modern)
            {
                Part(36, 52, arm, 12, 12, 8);
                Part(20, 52, 4, 12, 8, 20);
                Part(20, 36, 8, 12, 4, 8);
                Part(44, 36, arm, 12, 4 - arm, 8);
                Part(52, 52, arm, 12, 12, 8);
                Part(4, 36, 4, 12, 4, 20);
                Part(4, 52, 4, 12, 8, 20);
            }
            else
            {
                Part(44, 20, 4, 12, 12, 8, true);
                Part(4, 20, 4, 12, 8, 20, true);
            }
            Part(40, 8, 8, 8, 4, 0);
        }
        var image = new DrawingImage(group);
        image.Freeze();
        return image;
    }

    internal static ImageSource DrawFace(BitmapSource skin)
    {
        var group = new DrawingGroup();
        RenderOptions.SetBitmapScalingMode(group, BitmapScalingMode.NearestNeighbor);
        using (var draw = group.Open())
        {
            draw.DrawImage(new CroppedBitmap(skin, new Int32Rect(8, 8, 8, 8)), new Rect(0, 0, 8, 8));
            draw.DrawImage(new CroppedBitmap(skin, new Int32Rect(40, 8, 8, 8)), new Rect(0, 0, 8, 8));
        }
        var image = new DrawingImage(group);
        image.Freeze();
        return image;
    }

    /// <summary>The account's current skin, or null when it can't be read.</summary>
    internal static async Task<BitmapSource?> DownloadAsync(string? url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri) || uri.Scheme != Uri.UriSchemeHttps || !uri.Host.EndsWith(".minecraft.net", StringComparison.OrdinalIgnoreCase)) return null;
        try { return Validate(await Http.Client.GetByteArrayAsync(uri)); }
        catch (Exception ex) when (ex is HttpRequestException or OperationCanceledException or InvalidDataException or FileFormatException) { return null; }
    }

    internal static async Task UploadAsync(string accessToken, byte[] skin, bool slim, CancellationToken token)
    {
        using var request = new HttpRequestMessage(HttpMethod.Post, "https://api.minecraftservices.com/minecraft/profile/skins");
        request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", accessToken);
        var file = new ByteArrayContent(skin);
        file.Headers.ContentType = new MediaTypeHeaderValue("image/png");
        request.Content = new MultipartFormDataContent { { new StringContent(slim ? "slim" : "classic"), "variant" }, { file, "file", "skin.png" } };
        using var response = await Http.Client.SendAsync(request, token);
        if (!response.IsSuccessStatusCode) throw new HttpRequestException($"O Minecraft recusou a skin (HTTP {(int)response.StatusCode}).");
    }

    /// <summary>Offline accounts have no skin server, so CustomSkinLoader shows the picture on this PC.</summary>
    internal static async Task ApplyOfflineAsync(Installation item, string nickname, byte[] skin, ModrinthSource modrinth, CancellationToken token)
    {
        var file = await modrinth.GetFileAsync("customskinloader", CatalogKind.Mod, item.Minecraft, item.Loader, token);
        string mods = Path.Combine(item.Directory, "mods");
        if (!File.Exists(Path.Combine(mods, file.Name))) await modrinth.DownloadAsync(file, mods, null, token);
        string skins = Path.Combine(item.Directory, "CustomSkinLoader", "LocalSkin", "skins");
        Directory.CreateDirectory(skins);
        await File.WriteAllBytesAsync(Path.Combine(skins, nickname + ".png"), skin, token);
    }
}
