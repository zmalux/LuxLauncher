// LuxLauncher Ray Tracing: the solid world at a pixel, behind water and glass too.
struct Solid {
    present: bool,
    depth: f32,
    // The face's, and that of the texel on it.
    normal: vec3<f32>,
    detail: vec3<f32>,
    smoothness: f32,
    metal: bool,
    glow: f32,
    // How much of the light around gets into the texel.
    open: f32,
    albedo: vec3<f32>,
    light: vec2<f32>,
}

fn solid_depth(texel: vec2<i32>) -> f32 {
    return textureLoad(opaque_depth, clamp(texel, vec2<i32>(0), vec2<i32>(textureDimensions(opaque_depth)) - 1), 0);
}

fn solid_normal(texel: vec2<i32>) -> vec4<f32> {
    let kept = bitcast<vec4<f32>>(textureLoad(scene_surface, texel, 0));
    let depth = solid_depth(texel);
    // A mob in front has a depth of its own, and what a graphics card rounds is less than this. The line around the
    // block that is looked at lies 1/256 nearer than the block, whose light it takes.
    let nearer = depth / max(kept.w, 1e-9) - 1.0;
    let present = kept.w > 0.0 && depth > 0.0 && (abs(nearer) <= 2e-3 || abs(nearer - 1.0 / 255.0) <= 4e-4);
    let e = unpack2x16snorm(bitcast<u32>(kept.x));
    var n = vec3<f32>(e.x, 1.0 - abs(e.x) - abs(e.y), e.y);
    if n.y < 0.0 {
        n = vec3<f32>((1.0 - abs(n.z)) * sign(n.x), n.y, (1.0 - abs(n.x)) * sign(n.z));
    }
    return vec4<f32>(normalize(n), select(0.0, 1.0, present));
}

fn solid_at(texel: vec2<i32>) -> Solid {
    let normal = solid_normal(texel);
    let kept = bitcast<vec4<f32>>(textureLoad(scene_surface, texel, 0));
    let paint = textureLoad(scene_albedo, texel, 0);
    let light = unpack4x8unorm(paint.y);
    let color = unpack4x8unorm(paint.x);
    let metal = kept.y >= 2.0;
    let glow = floor(kept.z / 65536.0) / 255.0;
    return Solid(normal.w > 0.5 && light.w > 0.5, solid_depth(texel), normal.xyz, leaning(normal.xyz, kept.z),
        kept.y - select(0.0, 2.0, metal), metal, glow * glow * MOST_GLOW, color.a, color.rgb, light.xy);
}

fn leaning(normal: vec3<f32>, kept: f32) -> vec3<f32> {
    let low = kept - floor(kept / 65536.0) * 65536.0;
    let high = floor(low / 256.0);
    let lean = (vec2<f32>(high, low - high * 256.0) - 127.0) / 127.0;
    let sides = across(normal);
    return normalize(sides[0] * lean.x + sides[1] * lean.y + normal * sqrt(max(1.0 - dot(lean, lean), 0.01)));
}

// Whether two points lie on the same side of their blocks and lean the same way, from what is kept of them alone.
fn alike(a: vec4<u32>, b: vec4<u32>) -> bool {
    let one = u32(max(bitcast<f32>(a.z), 0.0));
    let other = u32(max(bitcast<f32>(b.z), 0.0));
    let across_it = abs(i32((one >> 8u) & 255u) - i32((other >> 8u) & 255u));
    let along_it = abs(i32(one & 255u) - i32(other & 255u));
    return a.x == b.x && max(across_it, along_it) < 24;
}
