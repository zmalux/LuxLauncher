using System.Globalization;
using System.Windows;
using System.Windows.Data;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using LuxLauncher.Core;

namespace LuxLauncher.UI;

/// <summary>Colour of each loader, so an installation is recognised at a glance.</summary>
internal static class LoaderBrush
{
    private static readonly Dictionary<Loader, Brush> Brushes = new()
    {
        [Loader.Vanilla] = Make(0x9BE08C), [Loader.Fabric] = Make(0xF0DDB4), [Loader.Quilt] = Make(0xE08CF0), [Loader.Forge] = Make(0x8FB4F2),
        [Loader.NeoForge] = Make(0xFFB072), [Loader.OptiFine] = Make(0x7FE3E8), [Loader.Horizon] = Make(0xFF9BD4)
    };

    private static SolidColorBrush Make(int rgb)
    {
        var brush = new SolidColorBrush(Color.FromRgb((byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb));
        brush.Freeze();
        return brush;
    }

    internal static Brush Of(Loader loader) => Brushes[loader];
}

public sealed class HiddenWhenEmpty : IValueConverter
{
    public object Convert(object? value, Type type, object parameter, CultureInfo culture) => value is null or "" ? Visibility.Collapsed : Visibility.Visible;
    public object ConvertBack(object value, Type type, object parameter, CultureInfo culture) => throw new NotSupportedException();
}

/// <summary>Loads a picture from the PC without keeping its file locked.</summary>
public sealed class LocalImage : IValueConverter
{
    internal static BitmapSource? Load(string? path, int width)
    {
        if (path == null || !System.IO.File.Exists(path)) return null;
        try
        {
            var image = new BitmapImage();
            image.BeginInit();
            image.CacheOption = BitmapCacheOption.OnLoad;
            image.CreateOptions = BitmapCreateOptions.IgnoreImageCache;
            image.UriSource = new Uri(path);
            image.DecodePixelWidth = width;
            image.EndInit();
            image.Freeze();
            return image;
        }
        catch (Exception ex) when (ex is System.IO.IOException or NotSupportedException or System.IO.FileFormatException or UnauthorizedAccessException) { return null; }
    }

    public object? Convert(object? value, Type type, object parameter, CultureInfo culture) => Load(value as string, int.Parse((string)parameter, CultureInfo.InvariantCulture));
    public object ConvertBack(object? value, Type type, object parameter, CultureInfo culture) => throw new NotSupportedException();
}

/// <summary>The picture of an installation, or the coloured drawing of its loader.</summary>
public sealed class InstallationIcon : FrameworkElement
{
    public static readonly DependencyProperty ItemProperty = DependencyProperty.Register(nameof(Item), typeof(Installation), typeof(InstallationIcon),
        new FrameworkPropertyMetadata(null, FrameworkPropertyMetadataOptions.AffectsRender));
    public Installation? Item { get => (Installation?)GetValue(ItemProperty); set => SetValue(ItemProperty, value); }

    protected override void OnRender(DrawingContext draw)
    {
        if (Item == null || ActualWidth <= 0) return;
        double side = Math.Min(ActualWidth, ActualHeight);
        var area = new Rect((ActualWidth - side) / 2, (ActualHeight - side) / 2, side, side);
        if (LocalImage.Load(Item.PicturePath, 128) is { } picture) { draw.DrawImage(picture, area); return; }
        var shape = PixelArt.Icon(Item.IsHorizon ? "rust" : "cube");
        double scale = side / Math.Max(shape.Bounds.Width, shape.Bounds.Height);
        draw.PushTransform(new MatrixTransform(scale, 0, 0, scale, area.X + (side - shape.Bounds.Width * scale) / 2 - shape.Bounds.X * scale, area.Y + (side - shape.Bounds.Height * scale) / 2 - shape.Bounds.Y * scale));
        draw.DrawGeometry(LoaderBrush.Of(Item.Loader), null, shape);
        draw.Pop();
    }
}

/// <summary>Loads a web picture at the size it is shown. A missing or unsupported picture stays empty.</summary>
public sealed class WebImage : IValueConverter
{
    public object? Convert(object? value, Type type, object parameter, CultureInfo culture)
    {
        if (!Uri.TryCreate(value as string, UriKind.Absolute, out var uri) || uri.Scheme != Uri.UriSchemeHttps) return null;
        var image = new BitmapImage();
        image.BeginInit();
        image.UriSource = uri;
        image.DecodePixelWidth = int.Parse((string)parameter, CultureInfo.InvariantCulture);
        image.EndInit();
        return image;
    }

    public object ConvertBack(object? value, Type type, object parameter, CultureInfo culture) => throw new NotSupportedException();
}
