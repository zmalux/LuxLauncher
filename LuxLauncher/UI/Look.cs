using System.Globalization;
using System.Windows;
using System.Windows.Data;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using LuxLauncher.Core;

namespace LuxLauncher.UI;

/// <summary>Colour and icon of each loader, so an installation is recognised at a glance.</summary>
public sealed class LoaderBrush : IValueConverter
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

    public object Convert(object value, Type type, object parameter, CultureInfo culture) => Brushes[value as Loader? ?? Loader.Vanilla];
    public object ConvertBack(object value, Type type, object parameter, CultureInfo culture) => throw new NotSupportedException();
}

public sealed class LoaderIcon : IValueConverter
{
    public object Convert(object value, Type type, object parameter, CultureInfo culture) => PixelArt.Icon(value is Loader.Horizon ? "rust" : "cube");
    public object ConvertBack(object value, Type type, object parameter, CultureInfo culture) => throw new NotSupportedException();
}

public sealed class HiddenWhenEmpty : IValueConverter
{
    public object Convert(object? value, Type type, object parameter, CultureInfo culture) => value is null or "" ? Visibility.Collapsed : Visibility.Visible;
    public object ConvertBack(object value, Type type, object parameter, CultureInfo culture) => throw new NotSupportedException();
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
