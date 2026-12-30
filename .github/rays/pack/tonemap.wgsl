// LuxLauncher Ray Tracing: from light to the screen.
override exposure: f32 = 1.0;

fn film(x: vec3<f32>) -> vec3<f32> {
    return clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn tonemap(input: TonemapInput) -> vec3<f32> {
    // Eyes open up in the dark, and not all the way.
    let outside = squared(frame.eye_light_smooth.y) * f32(frame.has_skylight);
    let bright = outside * mix(0.12, 1.0, daylight()) * (1.0 - 0.45 * frame.rain);
    let eyes = mix(1.0, 0.46, bright);
    var color = input.color * eyes * exposure;
    let gray = dot(color, frame.luminance);
    color = max(mix(vec3<f32>(gray), color, 1.10), vec3<f32>(0.0));
    let shown = film(color);
    // A brighter screen shows more of what is past white.
    let past = clamp(max(color.r, max(color.g, color.b)) / 9.0, 0.0, 1.0);
    return shown * (1.0 + (frame.headroom - 1.0) * past);
}
