using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace LuxLauncher.UI;

/// <summary>A box with stepped pixel corners and, optionally, a thick lower edge like a game button.</summary>
public sealed class PixelBorder : Decorator
{
    private static DependencyProperty Make<T>(string name, T value, bool layout = false) => DependencyProperty.Register(name, typeof(T), typeof(PixelBorder),
        new FrameworkPropertyMetadata(value, FrameworkPropertyMetadataOptions.AffectsRender | (layout ? FrameworkPropertyMetadataOptions.AffectsMeasure : 0)));

    public static readonly DependencyProperty FillProperty = Make<Brush?>(nameof(Fill), null);
    public static readonly DependencyProperty StrokeProperty = Make<Brush?>(nameof(Stroke), null);
    public static readonly DependencyProperty EdgeProperty = Make<Brush?>(nameof(Edge), null);
    public static readonly DependencyProperty DepthProperty = Make(nameof(Depth), 0.0, true);
    public static readonly DependencyProperty StepProperty = Make(nameof(Step), 3.0);
    public static readonly DependencyProperty ThicknessProperty = Make(nameof(Thickness), 0.0, true);
    public static readonly DependencyProperty PaddingProperty = Make(nameof(Padding), new Thickness(), true);
    public static readonly DependencyProperty ClipsChildProperty = Make(nameof(ClipsChild), false, true);

    public Brush? Fill { get => (Brush?)GetValue(FillProperty); set => SetValue(FillProperty, value); }
    public Brush? Stroke { get => (Brush?)GetValue(StrokeProperty); set => SetValue(StrokeProperty, value); }
    /// <summary>Colour of the lower edge, <see cref="Depth"/> units tall.</summary>
    public Brush? Edge { get => (Brush?)GetValue(EdgeProperty); set => SetValue(EdgeProperty, value); }
    public double Depth { get => (double)GetValue(DepthProperty); set => SetValue(DepthProperty, value); }
    public double Step { get => (double)GetValue(StepProperty); set => SetValue(StepProperty, value); }
    public double Thickness { get => (double)GetValue(ThicknessProperty); set => SetValue(ThicknessProperty, value); }
    public Thickness Padding { get => (Thickness)GetValue(PaddingProperty); set => SetValue(PaddingProperty, value); }
    public bool ClipsChild { get => (bool)GetValue(ClipsChildProperty); set => SetValue(ClipsChildProperty, value); }

    private Thickness Inset => new(Padding.Left + Thickness, Padding.Top + Thickness, Padding.Right + Thickness, Padding.Bottom + Thickness + Depth);

    protected override Size MeasureOverride(Size constraint)
    {
        var inset = Inset;
        double width = inset.Left + inset.Right, height = inset.Top + inset.Bottom;
        if (Child == null) return new(width, height);
        Child.Measure(new(Math.Max(0, constraint.Width - width), Math.Max(0, constraint.Height - height)));
        return new(Child.DesiredSize.Width + width, Child.DesiredSize.Height + height);
    }

    protected override Size ArrangeOverride(Size size)
    {
        if (Child == null) return size;
        var inset = Inset;
        var area = new Rect(inset.Left, inset.Top, Math.Max(0, size.Width - inset.Left - inset.Right), Math.Max(0, size.Height - inset.Top - inset.Bottom));
        Child.Arrange(area);
        Child.Clip = ClipsChild ? Shape(new Rect(area.Size), Math.Max(1, Step - Thickness / 2)) : null;
        return size;
    }

    protected override void OnRender(DrawingContext draw)
    {
        var area = new Rect(RenderSize);
        if (area.Width < Step * 4 || area.Height < Step * 4) { if (Fill != null) draw.DrawRectangle(Fill, null, area); return; }
        if (Depth > 0 && Edge != null) draw.DrawGeometry(Edge, null, Shape(area, Step));
        var face = new Rect(0, 0, area.Width, area.Height - Depth);
        if (Thickness > 0 && Stroke != null)
        {
            draw.DrawGeometry(Stroke, null, Shape(face, Step));
            face.Inflate(-Thickness, -Thickness);
        }
        if (Fill != null) draw.DrawGeometry(Fill, null, Shape(face, Step));
    }

    private static StreamGeometry Shape(Rect r, double s)
    {
        s = Math.Min(s, Math.Min(r.Width, r.Height) / 4);
        double l = r.Left, t = r.Top, e = r.Right, b = r.Bottom;
        var shape = new StreamGeometry();
        using (var c = shape.Open())
        {
            c.BeginFigure(new(l + 2 * s, t), true, true);
            c.PolyLineTo([new(e - 2 * s, t), new(e - 2 * s, t + s), new(e - s, t + s), new(e - s, t + 2 * s), new(e, t + 2 * s),
                new(e, b - 2 * s), new(e - s, b - 2 * s), new(e - s, b - s), new(e - 2 * s, b - s), new(e - 2 * s, b),
                new(l + 2 * s, b), new(l + 2 * s, b - s), new(l + s, b - s), new(l + s, b - 2 * s), new(l, b - 2 * s),
                new(l, t + 2 * s), new(l + s, t + 2 * s), new(l + s, t + s), new(l + 2 * s, t + s)], false, false);
        }
        shape.Freeze();
        return shape;
    }
}
