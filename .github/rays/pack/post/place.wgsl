// LuxLauncher Ray Tracing: which way each point faces and how far it is, for the next frame to find it again, and for
// how many frames it has been seen.
fn post(input: PostInput) -> vec4<f32> {
    let texel = vec2<i32>(input.uv * frame.resolution);
    let depth = textureLoad(scene_depth, texel, 0);
    if frame.has_ray_tracing == 0u || depth == 0.0 {
        return vec4<f32>(0.0);
    }
    let position = view_position(input.uv, depth);
    let surface = surface_at(texel);
    let normal = select(vec3<f32>(0.0, 1.0, 0.0), surface.normal, surface.present);
    // The sign of z goes with the distance, so that nothing is lost of it.
    let distance = length(position) * select(-1.0, 1.0, normal.z >= 0.0);
    var seen = 1.0;
    let before = position + frame.camera_motion;
    let clip = frame.previous_view_projection * vec4<f32>(before, 1.0);
    let uv = vec2<f32>(clip.x, -clip.y) / clip.w * 0.5 + 0.5;
    if clip.w > 0.0 && all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0)) {
        let size = vec2<f32>(textureDimensions(place_previous));
        let was = textureLoad(place_previous, vec2<i32>(uv * size), 0);
        let far = length(before);
        let facing = vec3<f32>(was.xy, sqrt(max(1.0 - dot(was.xy, was.xy), 0.0)) * sign(was.z));
        if abs(abs(was.z) - far) < 0.06 + far * 0.025 && dot(facing, normal) > 0.8 {
            seen = min(was.w + 1.0, 48.0);
        }
    }
    return vec4<f32>(normal.xy, distance, seen);
}
