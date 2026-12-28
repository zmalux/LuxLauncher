using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace LuxLauncher.UI;

/// <summary>The night garden behind the Play page, painted pixel by pixel and animated a few times per second.</summary>
public sealed class PixelScene : FrameworkElement
{
    private const int Pixel = 3;
    private static readonly int[] Bayer = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    private readonly DispatcherTimer timer;
    private WriteableBitmap? bitmap;
    private uint[] backdrop = [], frame = [];
    private readonly List<(int X, int Y, int Phase, bool Big)> stars = [];
    private readonly List<(int X, int Y)> windows = [];
    private readonly List<(double X, double Y, double Speed, double Sway, uint Color)> petals = [];
    private int width, height, horizon, moonX, moonY, catX, tick;

    public PixelScene()
    {
        RenderOptions.SetBitmapScalingMode(this, BitmapScalingMode.NearestNeighbor);
        timer = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(90) };
        timer.Tick += (_, _) => { tick++; Paint(); };
        IsVisibleChanged += (_, _) => UpdateTimer();
        Unloaded += (_, _) => timer.Stop();
        SizeChanged += (_, _) => Rebuild();
    }

    public static readonly DependencyProperty IsAnimatedProperty = DependencyProperty.Register(nameof(IsAnimated), typeof(bool), typeof(PixelScene),
        new PropertyMetadata(false, (sender, _) => ((PixelScene)sender).UpdateTimer()));
    public bool IsAnimated { get => (bool)GetValue(IsAnimatedProperty); set => SetValue(IsAnimatedProperty, value); }

    private void UpdateTimer() => timer.IsEnabled = IsAnimated && IsVisible;

    protected override void OnRender(DrawingContext draw)
    {
        if (bitmap != null) draw.DrawImage(bitmap, new Rect(0, 0, width * Pixel, height * Pixel));
    }

    private void Rebuild()
    {
        int w = (int)Math.Ceiling(ActualWidth / Pixel), h = (int)Math.Ceiling(ActualHeight / Pixel);
        if (w < 8 || h < 8 || (w == width && h == height)) return;
        (width, height) = (w, h);
        backdrop = new uint[w * h];
        frame = new uint[w * h];
        bitmap = new WriteableBitmap(w, h, 96, 96, PixelFormats.Bgr32, null);
        PaintBackdrop();
        Paint();
        InvalidateVisual();
    }

    private void Put(uint[] target, int x, int y, uint color)
    {
        if ((uint)x < (uint)width && (uint)y < (uint)height) target[y * width + x] = color;
    }

    private void Box(int x, int y, int w, int h, uint color)
    {
        for (int j = y; j < y + h; j++) for (int i = x; i < x + w; i++) Put(backdrop, i, j, color);
    }

    private static uint Mix(uint a, uint b, double t)
    {
        uint Channel(int shift) => (uint)(((a >> shift) & 255) * (1 - t) + ((b >> shift) & 255) * t) << shift;
        return Channel(16) | Channel(8) | Channel(0);
    }

    private void PaintBackdrop()
    {
        var random = new Random(27);
        stars.Clear(); windows.Clear(); petals.Clear();
        horizon = height * 72 / 100;
        moonX = width * 73 / 100;
        moonY = Math.Max(20, height * 27 / 100);

        uint[] sky = [0x150B2C, 0x1E1040, 0x2C1659, 0x432074, 0x63308F, 0x8C43A3, 0xB85DB0, 0xE084B9];
        for (int y = 0; y < height; y++)
            for (int x = 0; x < width; x++)
            {
                double level = Math.Pow(Math.Min(1, y / (double)horizon), 1.35) * (sky.Length - 1);
                double distance = Math.Sqrt((x - moonX) * (x - moonX) + (y - moonY) * (y - moonY));
                level += Math.Max(0, 1.7 * (1 - distance / 52));
                int band = (int)level;
                if (level - band > (Bayer[(y & 3) * 4 + (x & 3)] + 0.5) / 16) band++;
                backdrop[y * width + x] = sky[Math.Min(band, sky.Length - 1)];
            }

        for (int i = 0; i < width * horizon / 330; i++)
        {
            int x = random.Next(width), y = random.Next(horizon * 7 / 10);
            if (Math.Abs(x - moonX) < 22 && Math.Abs(y - moonY) < 22) continue;
            stars.Add((x, y, random.Next(60), random.Next(9) == 0));
        }

        // A square moon, as it should be.
        Box(moonX - 11, moonY - 11, 22, 22, 0xFFF0CB);
        Box(moonX - 11, moonY + 7, 22, 4, 0xF6D3B4);
        Box(moonX + 7, moonY - 11, 4, 22, 0xF6D3B4);
        foreach (var (x, y, w, h) in new[] { (-7, -6, 5, 4), (1, 0, 5, 5), (-5, 4, 3, 2), (3, -8, 3, 2) }) Box(moonX + x, moonY + y, w, h, 0xF3C9B4);

        for (int i = 0; i < 5; i++)
        {
            int x = random.Next(-20, width), y = horizon * (18 + random.Next(46)) / 100, w = 26 + random.Next(38);
            Box(x + 6, y - 3, w / 2, 3, 0x8A4FB4); Box(x, y, w, 4, 0x7A43A6); Box(x + 9, y + 4, w - 20, 2, 0x65348F);
        }

        Ridge(horizon - 25, 21, 0.021, 4, 0x6B3596, 0x7E43A8);
        Ridge(horizon - 12, 14, 0.034, 3, 0x45226F, 0x57308A);

        // The lake keeps the moon and the last light.
        int shore = height * 86 / 100;
        for (int y = horizon; y < shore; y++)
            for (int x = 0; x < width; x++)
            {
                uint mirror = backdrop[Math.Max(0, 2 * horizon - y - 1) * width + x];
                Put(backdrop, x, y, Mix(mirror, 0x241050, 0.45));
            }

        for (int x = 0; x < width; x++)
        {
            int top = Ground(x);
            for (int y = top; y < height; y++)
                Put(backdrop, x, y, y < top + 2 ? 0x7C4BC4u : y < top + 4 ? 0x5B33A0u : ((x / 3 + y / 3) % 7 == 0 ? 0x2A1650u : 0x22113Fu));
            if (random.Next(5) == 0) Put(backdrop, x, top - 1, 0x9C6BE0);
            if (random.Next(26) == 0) { Put(backdrop, x, top - 1, 0x6F41B5); Put(backdrop, x, top - 2, random.Next(2) == 0 ? 0xFFB3DDu : 0xFFE9B8u); }
        }

        House(width * 56 / 100);
        Tree(width * 90 / 100, 24, random);
        Tree(width * 79 / 100, 15, random);
        Tree(width * 46 / 100, 13, random);
        Lantern(width * 66 / 100);
        catX = width * 61 / 100 + 14;
        for (int i = 0; i < width / 9; i++)
            petals.Add((random.NextDouble() * width, random.NextDouble() * height, 0.25 + random.NextDouble() * 0.45, random.NextDouble() * 6, random.Next(3) == 0 ? 0xFFD3EAu : 0xFF9BD4u));
    }

    private int Ground(int x) => height * 86 / 100 + (int)Math.Round(Math.Sin(x * 0.027) * 2.4 + Math.Sin(x * 0.011 + 2) * 3) / 2 * 2;

    private void Ridge(int baseline, int size, double wave, int block, uint color, uint light)
    {
        for (int x = 0; x < width; x++)
        {
            int k = x / block * block;
            int top = baseline - (int)((Math.Sin(k * wave) * 0.5 + Math.Sin(k * wave * 2.3 + 1.7) * 0.3 + Math.Sin(k * wave * 0.37 + 4) * 0.4) * size) / block * block;
            for (int y = top; y < horizon; y++) Put(backdrop, x, y, y < top + 2 ? light : color);
        }
    }

    private void Tree(int x, int size, Random random)
    {
        int ground = Ground(x) + 1, trunk = Math.Max(3, size / 5), top = ground - size * 2;
        Box(x - trunk / 2, top + size / 2, trunk, ground - top - size / 2, 0x4A2447);
        Box(x - trunk / 2, top + size / 2, 1, ground - top - size / 2, 0x6E3A63);
        uint[] leaf = [0xB9468F, 0xDB64AC, 0xF389C6, 0xFFB5DE];
        int cell = Math.Max(3, size / 5);
        for (int j = -2; j <= 3; j++)
            for (int i = -4; i <= 3; i++)
            {
                double reach = Math.Abs(i + 0.5) / 4.2 + Math.Abs(j) / 4.0;
                if (reach > 1.12) continue;
                int shade = Math.Clamp(2 - j + (i < 0 ? 0 : -1) + random.Next(2), 0, 3);
                Box(x + i * cell, top + (j + 2) * cell, cell, cell, leaf[shade]);
                if (random.Next(3) == 0) Put(backdrop, x + i * cell + random.Next(cell), top + (j + 2) * cell + random.Next(cell), 0xFFDDF0);
            }
    }

    private void House(int x)
    {
        int ground = Ground(x + 12) + 1;
        Box(x, ground - 17, 26, 17, 0x5A3570);
        for (int y = 0; y < 17; y += 4) Box(x, ground - 17 + y, 26, 1, 0x482A5D);
        for (int i = 0; i < 8; i++) Box(x - 4 + i * 2, ground - 18 - i * 2, 34 - i * 4, 2, i % 2 == 0 ? 0x9A4590u : 0xB9579Fu);
        Box(x + 19, ground - 35, 4, 9, 0x482A5D);
        Box(x + 10, ground - 10, 6, 10, 0x2B1540);
        Put(backdrop, x + 14, ground - 5, 0xFFE9B8);
        windows.Add((x + 3, ground - 12));
        windows.Add((x + 19, ground - 12));
    }

    private void Lantern(int x)
    {
        int ground = Ground(x) + 1;
        Box(x, ground - 15, 2, 15, 0x3A2260);
        Box(x - 2, ground - 22, 6, 7, 0x3A2260);
        windows.Add((x - 1, ground - 21));
    }

    /// <summary>The launcher's kitten sits by the lantern, blinks and moves its tail.</summary>
    private void Cat()
    {
        string[] body = [".o.....o...", "ooo...ooo..", "opooooopo..", "ooooooooo..", "oeooooeoo..", "ookwnwkoo..", ".oowwwoo...", "..ooooo....", ".ooooooo...", ".oowwwoo...", ".oowwwoo...", "ooowwwooo..", "oowowowoo.."];
        bool blink = tick % 47 < 2;
        int top = Ground(catX + 4) + 1 - body.Length, wave = tick / 6 % 4;
        for (int y = 0; y < body.Length; y++)
            for (int x = 0; x < body[y].Length; x++)
                if (body[y][x] is not '.' and var c)
                    Put(frame, catX + x, top + y, c switch { 'p' or 'k' or 'n' => 0xFF9BD4u, 'w' => 0xF4E9FFu, 'e' => blink ? 0x9D6EF0u : 0x2B1458u, _ => 0xC39BFFu });
        int[] bend = wave switch { 0 => [0, 1, 2, 2, 2], 1 or 3 => [0, 1, 2, 2, 3], _ => [0, 1, 2, 3, 4] };
        for (int i = 0; i < bend.Length; i++) for (int j = 0; j < 2; j++) Put(frame, catX + 8 + bend[i] + j, top + body.Length - 2 - i, i == 4 ? 0xF4E9FFu : 0xA97BF2u);
    }

    private void Paint()
    {
        if (bitmap == null) return;
        Array.Copy(backdrop, frame, frame.Length);
        foreach (var (x, y, phase, big) in stars)
        {
            double glow = 0.55 + 0.45 * Math.Sin((tick + phase) * 0.16);
            uint color = Mix(frame[y * width + x], 0xFFF4E0, glow);
            Put(frame, x, y, color);
            if (!big || glow < 0.6) continue;
            uint soft = Mix(frame[y * width + x], 0xB48CF0, 0.6);
            Put(frame, x - 1, y, soft); Put(frame, x + 1, y, soft); Put(frame, x, y - 1, soft); Put(frame, x, y + 1, soft);
        }

        int shore = height * 86 / 100;
        for (int y = horizon + 1; y < shore; y += 2)
        {
            // Broken strips of light that widen toward the shore.
            int reach = 3 + (y - horizon) / 2 + (int)(2.5 * Math.Sin(y * 1.7 + tick * 0.19)), shift = (int)(3 * Math.Sin(y * 2.6 + tick * 0.07));
            for (int x = Math.Max(0, moonX + shift - reach); x < Math.Min(width, moonX + shift + reach); x++)
                if (y < Ground(x)) Put(frame, x, y, Mix(frame[y * width + x], 0xFFE3D6, 0.62));
        }

        for (int i = 0; i < windows.Count; i++)
        {
            var (x, y) = windows[i];
            uint light = (tick / 7 + i * 5) % 23 == 0 ? 0xFFD08Au : 0xFFE6A6u;
            for (int j = 0; j < 5; j++) for (int k = 0; k < 4; k++) Put(frame, x + k, y + j, light);
            foreach (var (a, b) in new[] { (-1, 1), (-1, 3), (4, 1), (4, 3), (1, -1), (2, 5) })
                if ((uint)(x + a) < width && (uint)(y + b) < height) Put(frame, x + a, y + b, Mix(frame[(y + b) * width + x + a], 0xFFC98A, 0.45));
        }

        Cat();
        foreach (var (x, y, speed, sway, color) in petals)
        {
            double drop = (y + tick * speed) % height;
            int left = (int)(((x - tick * speed * 0.55 + Math.Sin(tick * 0.06 + sway) * 4) % width + width) % width);
            Put(frame, left, (int)drop, color);
            if (speed > 0.5) Put(frame, left + 1, (int)drop, color);
        }
        bitmap.WritePixels(new Int32Rect(0, 0, width, height), frame, width * 4, 0);
    }
}
