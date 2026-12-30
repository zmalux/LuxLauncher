// LuxLauncher Ray Tracing: mobs and chests stand in the same light as the blocks around them.
fn entity(input: EntityInput) -> Surface {
    var base = input.albedo.rgb * input.tint.rgb;
    base = mix(base, input.overlay.rgb, input.overlay.a);
    if input.full_light && input.light.y > 0.99 && frame.eye_light_smooth.y < 0.95 {
        return Surface(vec4<f32>(through_air(base * GLOW * 0.7, input.position), input.albedo.a * input.tint.a));
    }
    var light = deep_light() + block_level(input.light.x) * 0.7 + open_sky(input.normal) * squared(input.light.y) * 0.85;
    let facing = dot(input.normal, frame.light_direction);
    if facing > 0.0 && input.light.y > 0.2 {
        var sun = smoothstep(0.86, 0.97, input.light.y);
        if frame.has_ray_tracing == 1u {
            sun = select(1.0, 0.0, trace_any(input.position + input.normal * 0.05, frame.light_direction, 160.0));
        }
        light += body_light() * facing * sun;
    }
    return Surface(vec4<f32>(through_air(base * light, input.position), input.albedo.a * input.tint.a));
}
