// LuxLauncher Ray Tracing: the light on the picture.
override shadows: f32 = 0.8;
override torches: f32 = 1.0;

// The light around a pixel, without what lies on another surface: one ray a pixel is grainy.
fn even(pixel: vec2<i32>, depth: f32) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(lux_light));
    var sum = vec4<f32>(0.0);
    var weights = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let at = clamp(pixel + vec2<i32>(x, y), vec2<i32>(0), size - 1);
            // Reversed depth falls with one over the distance: the ratio says how far apart.
            let apart = abs(textureLoad(scene_depth, at, 0) / depth - 1.0);
            let weight = exp(-f32(x * x + y * y) * 0.25) * max(1.0 - apart * 25.0, 0.0);
            sum += textureLoad(lux_light, at, 0) * weight;
            weights += weight;
        }
    }
    return sum / max(weights, 0.001);
}

fn post(input: PostInput) -> vec4<f32> {
    if frame.has_ray_tracing == 0u || input.depth == 0.0 {
        return input.color;
    }
    let pixel = vec2<i32>(input.pixel);
    let position = view_position(input.uv, input.depth);
    let away = max(abs(position.x), abs(position.z));
    let near = 1.0 - smoothstep(0.8, 1.0, away / max(frame.ray_distance, 1.0));
    if near <= 0.0 {
        return input.color;
    }
    let light = even(pixel, input.depth);
    let surface = surface_at(pixel);
    let sky = smoothstep(0.35, 0.95, select(frame.eye_light_smooth.y, surface.data, surface.present));

    // Shadows come with the sun and go as it sets, and the moon's are faint.
    let height = frame.sun_direction.y;
    let body = select(0.4, 1.0, height > 0.0) * smoothstep(0.02, 0.18, abs(height));
    let strength = body * sky * near * (1.0 - 0.8 * frame.rain) * f32(frame.dimension == 0);
    let shade = mix(vec3<f32>(1.0), vec3<f32>(0.24, 0.3, 0.44), shadows);
    // Gold while the sun is low, and nearly white over the head.
    let warm = mix(vec3<f32>(1.34, 1.04, 0.74), vec3<f32>(1.2, 1.13, 1.02), smoothstep(0.1, 0.55, height));
    let sun = mix(vec3<f32>(1.0), warm, shadows * f32(height > 0.0));
    var color = input.color.rgb * mix(vec3<f32>(1.0), mix(shade, sun, light.a), strength);

    // A torch shows little in the sun, and the most in the dark.
    let day = sky * clamp(height * 3.0 + 0.2, 0.0, 1.0) * light.a;
    color *= 1.0 + light.rgb * torches * 2.2 * near * (1.0 - 0.85 * day);
    return vec4<f32>(color, input.color.a);
}
