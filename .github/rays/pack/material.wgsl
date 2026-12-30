// LuxLauncher Ray Tracing: blocks as light finds them, and water.
override reflections: f32 = 1.0;

// How still water leans at `at`, a place in the world.
fn waves(at: vec2<f32>) -> vec2<f32> {
    let t = frame.time;
    let e = 0.12;
    let p = vec3<f32>(at * 0.55 + vec2<f32>(t * 0.22, t * 0.13), t * 0.35);
    let q = vec3<f32>(at.yx * 1.35 - vec2<f32>(t * 0.31, t * 0.19), t * 0.5 + 9.0);
    let x = vec3<f32>(e, 0.0, 0.0);
    let y = vec3<f32>(0.0, e, 0.0);
    let big = vec2<f32>(puffs(p + x) - puffs(p - x), puffs(p + y) - puffs(p - y));
    let small = vec2<f32>(puffs(q + y) - puffs(q - y), puffs(q + x) - puffs(q - x));
    return big * 0.19 + small * 0.12;
}

fn water(input: MaterialInput) -> Surface {
    let view = normalize(input.position);
    let distance = length(input.position);
    let level = abs(input.normal.y) > 0.95;
    var lean = vec2<f32>(0.0);
    if level {
        let place = input.position.xz + fract(frame.camera_position.xz / 256.0) * 256.0;
        lean = waves(place) / (1.0 + distance * 0.012);
    }
    var normal = input.normal;
    if level {
        normal = normalize(vec3<f32>(lean.x, sign(input.normal.y), lean.y));
    }
    let open = squared(input.light.y);
    let around = plain_light(vec3<f32>(0.0, 1.0, 0.0), input.light);

    // What is behind it, bent by the waves.
    let size = vec2<i32>(textureDimensions(opaque_depth));
    var uv = input.screen;
    let bent = uv + lean * 0.35 / (1.0 + distance * 0.12);
    let bent_depth = textureLoad(opaque_depth, clamp(vec2<i32>(bent * vec2<f32>(size)), vec2<i32>(0), size - 1), 0);
    if length(place_of(bent, bent_depth)) > distance {
        uv = bent;
    }
    let texel = clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - 1);
    let depth = textureLoad(opaque_depth, texel, 0);
    let behind = textureLoad(opaque_color, texel, 0).rgb;
    var thick = 80.0;
    if depth > 0.0 {
        thick = min(length(place_of(uv, depth) - input.position), 80.0);
    }
    if frame.eye_in == 1u {
        // From below, the sky shows straight up, and the bottom again along the surface.
        let up = smoothstep(0.55, 0.75, abs(view.y));
        let deep = vec3<f32>(0.012, 0.10, 0.15) * dot(around, frame.luminance);
        return Surface(vec4<f32>(through_air(mix(deep, behind, up), input.position), 1.0));
    }
    let tint = input.shaded_tint.rgb / max(max(input.shaded_tint.r, max(input.shaded_tint.g, input.shaded_tint.b)), 0.01);
    let left = exp(-thick * vec3<f32>(0.42, 0.115, 0.075));
    let own = mix(vec3<f32>(0.012, 0.115, 0.145), tint * vec3<f32>(0.03, 0.10, 0.16), 0.35) * around;
    var color = behind * left + own * (1.0 - exp(-thick * 0.22));

    // Foam where it meets the land.
    if level {
        let place = input.position.xz + fract(frame.camera_position.xz / 256.0) * 256.0;
        let depth_down = thick * abs(view.y);
        let edge = (1.0 - smoothstep(0.02, 0.5, depth_down)) * puffs(vec3<f32>(place * 3.1, frame.time * 0.6));
        color = mix(color, around * 0.55, smoothstep(0.25, 0.7, edge) * 0.55);
    }

    var away = reflect(view, normal);
    if level && away.y < 0.012 {
        away = normalize(vec3<f32>(away.x, 0.012, away.z));
    }
    var seen = vec4<f32>(mix(deep_light(), sky_light(away), open), 0.0);
    if frame.has_ray_tracing == 1u {
        seen = mirrored(input.position + input.normal * 0.02, away, input.light.y);
    }
    let along = 1.0 - clamp(-dot(view, normal), 0.0, 1.0);
    let part = (0.05 + 0.95 * pow(along, 4.5)) * reflections;
    color = mix(color, seen.rgb, clamp(part, 0.0, 1.0));
    let glint = pow(max(dot(away, frame.light_direction), 0.0), 900.0);
    color += body_light() * glint * 9.0 * open * (1.0 - seen.a) * reflections;
    return Surface(vec4<f32>(through_air(color, input.position), 1.0));
}

fn material(input: MaterialInput) -> Surface {
    if input.fluid == 1u {
        return water(input);
    }
    let base = base_color(input.albedo.rgb, input.shaded_tint.rgb, input.normal, input.emission);
    let glow = glow_of(input.albedo.rgb, input.emission);
    if !input.translucent {
        // Metal and polished stone reflect, and so does what the rain made wet.
        var gloss = 0.0;
        if (input.tags & 1u) != 0u {
            gloss = 0.9;
        } else if (input.tags & 2u) != 0u {
            gloss = 0.34;
        }
        if frame.wetness > 0.0 && input.normal.y > 0.9 && input.light.y > 0.9 && frame.precipitation == 1u {
            let place = input.position.xz + fract(frame.camera_position.xz / 256.0) * 256.0;
            let puddle = smoothstep(0.42, 0.62, puffs(vec3<f32>(place * 0.31, 5.0)));
            gloss = max(gloss, frame.wetness * (0.18 + 0.62 * puddle));
        }
        set_surface(input.normal, gloss, glow);
        set_surface_albedo(base, input.light, 1.0);
        let lit = base * (plain_light(input.normal, input.light) + glow * GLOW);
        return Surface(vec4<f32>(through_air(lit, input.position), 1.0));
    }
    var light = plain_light(input.normal, input.light);
    var alpha = input.albedo.a;
    var color = base * (light + glow * GLOW);
    if frame.has_ray_tracing == 1u && (input.tags & 4u) != 0u && reflections > 0.0 {
        let view = normalize(input.position);
        let away = reflect(view, input.normal);
        let along = 1.0 - clamp(-dot(view, input.normal), 0.0, 1.0);
        let part = (0.04 + 0.96 * pow(along, 5.0)) * reflections;
        let seen = mirrored(input.position + input.normal * 0.02, away, input.light.y).rgb;
        let whole = alpha + part * (1.0 - alpha);
        color = mix(color * alpha, seen, part) / max(whole, 0.001);
        alpha = whole;
    }
    return Surface(vec4<f32>(through_air(color, input.position), alpha));
}
