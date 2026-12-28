using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace LuxLauncher.Core;

/// <summary>The square picture an installation shows in the lists. Kept small, whatever the player chose.</summary>
internal static class InstallationPicture
{
    private const int Size = 256;

    internal static void Save(Installation item, byte[] picture)
    {
        BitmapFrame frame;
        try { frame = BitmapDecoder.Create(new MemoryStream(picture), BitmapCreateOptions.IgnoreColorProfile, BitmapCacheOption.OnLoad).Frames[0]; }
        catch (Exception ex) when (ex is NotSupportedException or FileFormatException or ArgumentException or System.Runtime.InteropServices.COMException) { throw new InvalidDataException("Esta imagem não pôde ser aberta. Use PNG ou JPG."); }

        int side = Math.Min(frame.PixelWidth, frame.PixelHeight);
        var square = new CroppedBitmap(frame, new Int32Rect((frame.PixelWidth - side) / 2, (frame.PixelHeight - side) / 2, side, side));
        int size = Math.Min(side, Size);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(new TransformedBitmap(square, new ScaleTransform(size / (double)side, size / (double)side))));
        Directory.CreateDirectory(item.Directory);
        string temporary = item.PicturePath + ".tmp";
        using (var stream = File.Create(temporary)) encoder.Save(stream);
        File.Move(temporary, item.PicturePath, true);
    }

    /// <summary>The project's own picture. A modpack without one keeps the drawing of its loader.</summary>
    internal static async Task DownloadAsync(Installation item, string? url, CancellationToken token)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri) || uri.Scheme != Uri.UriSchemeHttps) return;
        try { Save(item, await Http.Client.GetByteArrayAsync(uri, token)); }
        catch (Exception ex) when (ex is System.Net.Http.HttpRequestException or InvalidDataException or IOException) { }
    }
}
