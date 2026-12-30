// LuxLauncher Ray Tracing: how much of the air before each point the sun reaches.
override shafts_strength: f32 = 1.0;

fn post(input: PostInput) -> vec4<f32> {
    if frame.has_ray_tracing == 0u || frame.has_skylight == 0u || shafts_strength <= 0.0 || frame.light_direction.y <= 0.01 {
        return vec4<f32>(0.0);
    }
    let texel = vec2<i32>(input.uv * frame.resolution);
    let depth = textureLoad(scene_depth, texel, 0);
    let position = view_position(input.uv, max(depth, 1e-6));
    let whole = length(position);
    let far = min(whole, min(frame.ray_distance, 96.0));
    let direction = position / max(whole, 0.001);
    var lit = 0.0;
    let offset = dither(input.pixel, 0.0);
    for (var i = 0; i < 6; i++) {
        let along = (f32(i) + offset) / 6.0;
        if !trace_any(direction * along * far, frame.light_direction, 160.0) {
            lit += 1.0 / 6.0;
        }
    }
    let thick = select(0.0065, 0.05, frame.eye_in == 1u);
    return vec4<f32>(lit * (1.0 - exp(-far * thick)) * shafts_strength, 0.0, 0.0, 1.0);
}
