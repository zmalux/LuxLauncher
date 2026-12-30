// LuxLauncher Ray Tracing: every block is as the game draws it, and water also reflects what a ray
// off it meets.
override mirror: f32 = 0.9;

// How far a reflected ray looks, in blocks.
const REACH: f32 = 96.0;

// Small waves over still water: how its surface leans at `at`, a place in the world.
fn waves(at: vec2<f32>) -> vec2<f32> {
    let t = frame.time;
    let a = sin(at.x * 1.7 + at.y * 0.9 + t * 1.3) + 0.6 * sin(at.x * -3.1 + at.y * 2.3 + t * 1.9);
    let b = sin(at.y * 1.9 - at.x * 0.7 + t * 1.1) + 0.6 * sin(at.y * 3.3 + at.x * 2.7 - t * 1.7);
    return vec2<f32>(a, b) * 0.012;
}

fn material(input: MaterialInput) -> Surface {
    let lit = input.albedo * vec4<f32>(input.lit_tint, 1.0);
    if !input.translucent {
        // The passes after this one need to know how much of the sky reaches a point.
        set_surface(input.normal, 0.0, input.light.y);
        return Surface(lit);
    }
    if input.fluid != 1u || frame.has_ray_tracing == 0u || mirror <= 0.0 || frame.eye_in == 1u {
        return Surface(lit);
    }
    var normal = input.normal;
    if normal.y > 0.95 {
        let place = input.position.xz + fract(frame.camera_position.xz / 512.0) * 512.0;
        let lean = waves(place);
        normal = normalize(vec3<f32>(lean.x, 1.0, lean.y));
    }
    let view = normalize(input.position);
    var away = reflect(view, normal);
    // A wave may turn a ray into the water it leaves.
    if input.normal.y > 0.95 && away.y < 0.01 {
        away = normalize(vec3<f32>(away.x, 0.01, away.z));
    }
    // The sky over the water: the horizon's colour low down, and the sun in it.
    let open = smoothstep(0.2, 0.9, input.light.y);
    let glow = pow(max(dot(away, frame.sun_direction), 0.0), 600.0) * (1.0 - frame.rain);
    let sky = mix(frame.fog_color, frame.sky_color, smoothstep(0.0, 0.5, away.y));
    var seen = mix(lit.rgb, sky + vec3<f32>(3.0, 2.5, 1.8) * glow, open);

    let origin = input.position + input.normal * 0.02;
    let hit = trace_layers(origin, away, REACH, RAY_SOLID | RAY_ENTITY);
    if hit.distance >= 0.0 {
        let day = clamp(frame.sun_direction.y * 2.5 + 0.3, 0.06, 1.0) * (1.0 - 0.3 * frame.rain);
        let block = hit.light.x * hit.light.x * vec3<f32>(1.0, 0.8, 0.6);
        let light = max(vec3<f32>(hit.light.y * hit.light.y * day), block);
        let surface = hit.albedo.rgb * hit.shaded_tint.rgb * max(light, vec3<f32>(hit.emission));
        // The far end of the scene fades into the sky and does not stop at a line.
        seen = mix(surface, seen, smoothstep(0.7, 1.0, hit.distance / REACH));
    }
    // Water reflects little from above and nearly everything along it (Schlick).
    let along = 1.0 - clamp(-dot(view, normal), 0.0, 1.0);
    let part = clamp(0.16 + 0.84 * pow(along, 4.0), 0.0, 1.0) * mirror;
    return Surface(vec4<f32>(mix(lit.rgb, seen, part), mix(lit.a, 1.0, part)));
}
