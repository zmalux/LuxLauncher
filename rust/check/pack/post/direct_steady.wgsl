// LuxLauncher Ray Tracing: the rays of the last frames together, held to what is around them now.
fn post(input: PostInput) -> vec4<f32> {
    let texel = vec2<i32>(input.pixel);
    let size = vec2<i32>(textureDimensions(direct_rays));
    let now = textureLoad(direct_rays, texel, 0);
    if frame.has_ray_tracing == 0u || solid_depth(texel) == 0.0 {
        return now;
    }
    let half_size = vec2<i32>(textureDimensions(place));
    let seen = textureLoad(place, clamp(texel / 2, vec2<i32>(0), half_size - 1), 0).w;
    if seen <= 1.5 {
        return now;
    }
    var mean = vec4<f32>(0.0);
    var squares = vec4<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let one = textureLoad(direct_rays, clamp(texel + vec2<i32>(x, y) * 2, vec2<i32>(0), size - 1), 0);
            mean += one;
            squares += one * one;
        }
    }
    mean /= 9.0;
    let spread = sqrt(max(squares / 9.0 - mean * mean, vec4<f32>(0.0)));
    let position = view_position(input.uv, solid_depth(texel));
    let clip = frame.previous_view_projection * vec4<f32>(position + frame.camera_motion, 1.0);
    let uv = vec2<f32>(clip.x, -clip.y) / clip.w * 0.5 + 0.5;
    var before = textureSampleLevel(direct_light_previous, linear_sampler, uv, 0.0);
    before = clamp(before, mean - spread * 1.4 - 0.01, mean + spread * 1.4 + 0.01);
    return mix(before, now, 1.0 / min(seen, 14.0));
}
