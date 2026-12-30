// LuxLauncher Ray Tracing: the sky, with a round sun, the moon, stars and clouds of its own.
fn scattered(at: vec3<f32>) -> vec3<f32> {
    let p = fract(at * vec3<f32>(0.1031, 0.1030, 0.0973));
    let q = p + dot(p, p.yxz + 33.33);
    return fract((q.xxy + q.yxx) * q.zyx);
}

fn stars(direction: vec3<f32>) -> vec3<f32> {
    // They turn with the sun.
    let x = frame.sun_direction;
    let side = normalize(cross(x, vec3<f32>(0.0, 0.3, 1.0)));
    let d = vec3<f32>(dot(direction, x), dot(direction, side), dot(direction, cross(x, side))) * 90.0;
    let cell = floor(d);
    let random = scattered(cell);
    if random.x < 0.965 {
        return vec3<f32>(0.0);
    }
    let apart = length(d - cell - 0.3 - 0.4 * random.yzx);
    let twinkle = 0.75 + 0.25 * sin(frame.time * (1.5 + 3.0 * random.y) + random.z * 40.0);
    let color = mix(vec3<f32>(0.7, 0.82, 1.2), vec3<f32>(1.2, 0.95, 0.75), random.z);
    return color * smoothstep(0.28, 0.0, apart) * (0.4 + 1.6 * random.y) * twinkle;
}

fn sky(input: SkyInput) -> vec4<f32> {
    let direction = input.direction;
    var color = sky_light(direction);
    let sun = frame.sun_direction;
    let clear = (1.0 - frame.rain) * smoothstep(-0.05, 0.02, direction.y);
    let night = 1.0 - daylight();
    if night > 0.01 {
        color += stars(direction) * night * clear * 0.7;
        let moon = dot(direction, frame.moon_direction);
        if moon > 0.9985 {
            let face = (direction - frame.moon_direction * moon) * 22.0;
            let marks = 0.72 + 0.4 * puffs(face * 5.0 + 11.0);
            // The lit part gets smaller with the phase and grows again.
            let phase = abs(f32(frame.moon_phase) - 4.0) / 4.0;
            let side = normalize(cross(frame.moon_direction, vec3<f32>(0.0, 0.0, 1.0)));
            let part = smoothstep(-0.12, 0.12, dot(face, side) * 0.8 + phase * 2.0 - 1.0);
            color += vec3<f32>(0.9, 0.97, 1.1) * marks * smoothstep(0.9985, 0.99875, moon) * (0.06 + 1.4 * part) * night * clear;
        }
    }
    let disc = smoothstep(0.99905, 0.99935, dot(direction, sun));
    color += body_light() * disc * 6.0 * clear * step(0.0, sun.y);
    // Each pixel looks between the steps of the ones beside it.
    let clip = frame.previous_view_projection * vec4<f32>(direction * 1000.0 + frame.camera_motion, 1.0);
    let pixel = floor(clip.xy / max(clip.w, 0.001) * frame.resolution * 0.25);
    let veil = clouds(direction, 24, fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715)))));
    color = mix(color, veil.rgb, veil.a);
    return vec4<f32>(color, 1.0);
}
