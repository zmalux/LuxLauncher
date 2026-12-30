// LuxLauncher Ray Tracing: what a ray finds.
const SOLID_AND_MOBS: u32 = RAY_SOLID | RAY_ENTITY;

// Even noise over the screen that moves on each frame, and its own for each `use_of`.
fn dither(pixel: vec2<f32>, use_of: f32) -> f32 {
    let moved = pixel + 5.588238 * f32(frame.frame_index % 64u);
    return fract(52.9829189 * fract(dot(moved, vec2<f32>(0.06711056, 0.00583715))) + use_of * 0.61803399);
}

// The light of what a ray met, with a ray of its own to the sun.
fn met(hit: RayHit) -> vec3<f32> {
    let base = base_color(hit.albedo.rgb, hit.shaded_tint.rgb, hit.normal, hit.emission);
    var light = deep_light() + block_level(hit.light.x) + open_sky(hit.normal) * squared(hit.light.y) * 0.8;
    let facing = dot(hit.normal, frame.light_direction);
    if facing > 0.0 && hit.light.y > 0.2 && frame.has_skylight == 1u {
        if !trace_any(hit.position + hit.normal * 0.02, frame.light_direction, 160.0) {
            light += body_light() * facing;
        }
    }
    return base * (light + glow_of(hit.albedo.rgb, hit.emission) * GLOW);
}

// What lies along a mirrored ray: the world, or the sky with its clouds.
fn mirrored(origin: vec3<f32>, direction: vec3<f32>, sky: f32) -> vec4<f32> {
    let hit = trace_layers(origin, direction, 140.0, SOLID_AND_MOBS);
    if hit.distance >= 0.0 {
        return vec4<f32>(through_air(met(hit), hit.position), 1.0);
    }
    var color = sky_light(direction);
    let veil = clouds(direction, 4, 0.5);
    color = mix(color, veil.rgb, veil.a);
    return vec4<f32>(mix(deep_light() * 0.4, color, smoothstep(0.1, 0.6, sky)), 0.0);
}

// Any two directions across `normal`.
fn across(normal: vec3<f32>) -> mat2x3<f32> {
    let other = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(normal.x) > 0.7);
    let side = normalize(cross(normal, other));
    return mat2x3<f32>(side, cross(normal, side));
}
