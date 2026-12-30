// LuxLauncher Ray Tracing: bounced light, gathered over the last frames.
fn post(input: PostInput) -> vec4<f32> {
    let texel = vec2<i32>(input.pixel);
    let now = textureLoad(bounce_rays, texel, 0);
    let here = textureLoad(place, texel, 0);
    if frame.has_ray_tracing == 0u || here.w <= 1.5 {
        return now;
    }
    let depth = textureLoad(scene_depth, vec2<i32>(input.uv * frame.resolution), 0);
    let position = view_position(input.uv, depth);
    let clip = frame.previous_view_projection * vec4<f32>(position + frame.camera_motion, 1.0);
    let uv = vec2<f32>(clip.x, -clip.y) / clip.w * 0.5 + 0.5;
    let before = textureSampleLevel(bounced_light_previous, linear_sampler, uv, 0.0);
    return mix(before, now, 1.0 / min(here.w, 40.0));
}
