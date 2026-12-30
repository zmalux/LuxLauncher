// LuxLauncher Ray Tracing: one ray a point into the half of the world it faces, for the light that comes back from the
// sky and from what the sun and the torches light.
fn post(input: PostInput) -> vec4<f32> {
    let texel = vec2<i32>(input.uv * frame.resolution);
    let depth = textureLoad(scene_depth, texel, 0);
    if frame.has_ray_tracing == 0u || depth == 0.0 {
        return vec4<f32>(0.0);
    }
    let surface = surface_at(texel);
    let position = view_position(input.uv, depth);
    if !surface.present || max(abs(position.x), abs(position.z)) > frame.ray_distance {
        return vec4<f32>(0.0);
    }
    let normal = surface.normal;
    let sides = across(normal);
    let turn = dither(input.pixel, 0.0) * 2.0 * PI;
    let height = dither(input.pixel, 1.0);
    let out = sqrt(height);
    let direction = normalize((sides[0] * cos(turn) + sides[1] * sin(turn)) * out + normal * sqrt(max(1.0 - height, 0.0001)));
    let origin = position + normal * (0.01 + 0.0015 * length(position));
    let hit = trace(origin, direction, 48.0);
    if hit.distance < 0.0 {
        let open = albedo_at(texel).light.y;
        var sky = sky_light(direction);
        sky = mix(sky, vec3<f32>(dot(sky, frame.luminance)) * vec3<f32>(1.04, 1.0, 0.98), 0.35);
        // A long way inside, what a ray misses is not the sky.
        return vec4<f32>(mix(deep_light(), sky, smoothstep(0.02, 0.3, open)), 1.0);
    }
    return vec4<f32>(min(met(hit), vec3<f32>(6.0)), 1.0);
}
