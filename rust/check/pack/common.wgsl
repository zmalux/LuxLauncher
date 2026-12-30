// LuxLauncher Ray Tracing: what every stage knows of the light. Colours are linear, and 1 is white.
override sunlight: f32 = 1.0;
override cloud_amount: f32 = 0.5;
override fog_amount: f32 = 1.0;

const PI: f32 = 3.14159265;
// Torch light, and how strong a block's own glow is beside white.
const WARM: vec3<f32> = vec3<f32>(1.0, 0.62, 0.33);
const GLOW: f32 = 3.2;

fn squared(x: f32) -> f32 {
    return x * x;
}

// Smooth noise in space, 0..1. The texture's green is its red one layer further.
fn puffs(p: vec3<f32>) -> f32 {
    let cell = floor(p);
    var f = p - cell;
    f = f * f * (3.0 - 2.0 * f);
    let at = cell.xy + vec2<f32>(37.0, 239.0) * cell.z + f.xy + 0.5;
    let layers = textureSampleLevel(grain, grain_sampler, at / 256.0, 0.0).rg;
    return mix(layers.x, layers.y, f.z);
}

// How much it is day, and how near the sun is to the horizon.
fn daylight() -> f32 {
    return smoothstep(-0.1, 0.14, frame.sun_direction.y);
}
fn dusk() -> f32 {
    let y = frame.sun_direction.y;
    return smoothstep(-0.2, -0.02, y) * (1.0 - smoothstep(0.06, 0.36, y));
}

// The light that comes straight from the sun or the moon.
fn body_light() -> vec3<f32> {
    if frame.has_skylight == 0u {
        return vec3<f32>(0.0);
    }
    let y = frame.sun_direction.y;
    let gold = mix(vec3<f32>(1.0, 0.40, 0.12), vec3<f32>(1.0, 0.89, 0.73), smoothstep(0.0, 0.42, y));
    // A low sun gives as much to what it falls along, so that its long shadows are seen.
    let sun = gold * 4.8 * smoothstep(-0.005, 0.05, y) * mix(1.9, 1.0, smoothstep(0.05, 0.6, y));
    let moon = vec3<f32>(0.32, 0.48, 0.86) * 0.15 * smoothstep(0.005, 0.12, -y);
    return (sun + moon) * sunlight * (1.0 - 0.95 * frame.rain);
}

// What is around where no sky reaches: nearly nothing in a cave, more in the Nether and the End.
fn deep_light() -> vec3<f32> {
    let seen = 0.6 * frame.night_vision;
    if frame.dimension == -1 {
        return vec3<f32>(0.30, 0.19, 0.15) + frame.fog_color * 0.4 + seen;
    }
    if frame.dimension == 1 {
        return vec3<f32>(0.27, 0.22, 0.34) + seen;
    }
    return vec3<f32>(0.010, 0.012, 0.017) * (1.0 + 3.0 * frame.brightness) + seen;
}

// The sky without what is in it.
fn sky_light(direction: vec3<f32>) -> vec3<f32> {
    if frame.has_skylight == 0u {
        return max(frame.fog_color, deep_light() * 0.5);
    }
    let up = max(direction.y, 0.0);
    let sun = frame.sun_direction;
    let low = pow(1.0 - up, 3.4);
    let day = mix(vec3<f32>(0.075, 0.27, 0.90), vec3<f32>(0.42, 0.70, 1.12), low);
    let night = mix(vec3<f32>(0.010, 0.019, 0.052), vec3<f32>(0.034, 0.055, 0.115), low);
    var color = mix(night, day, daylight());

    // The sun's side of a low sun burns, and the other one turns to purple.
    let flat_direction = direction.xz / max(length(direction.xz), 0.001);
    let flat_sun = sun.xz / max(length(sun.xz), 0.001);
    let toward = dot(flat_direction, flat_sun) * 0.5 + 0.5;
    let burning = mix(vec3<f32>(0.46, 0.27, 0.46), vec3<f32>(1.30, 0.42, 0.10), toward * toward);
    color = mix(color, color * 0.5 + burning * exp(-up * 4.5), dusk());

    let near = max(dot(direction, sun), 0.0);
    let halo = pow(near, 12.0) * 0.12 + pow(near, 120.0) * 0.55;
    color += mix(vec3<f32>(1.0, 0.76, 0.50), vec3<f32>(1.0, 0.42, 0.12), dusk()) * halo * smoothstep(-0.12, 0.05, sun.y);
    color += vec3<f32>(0.25, 0.38, 0.62) * pow(max(-dot(direction, sun), 0.0), 60.0) * 0.12 * (1.0 - daylight());

    let gray = vec3<f32>(0.85, 0.95, 1.05) * dot(color, frame.luminance) * 0.62;
    color = mix(color, gray, frame.rain * 0.92) * (1.0 - 0.5 * frame.thunder);
    // Under the horizon lies the haze of far land.
    return color * mix(1.0, 0.62, smoothstep(0.0, -0.4, direction.y));
}

// How much more of the sky's light gets into shade than its colour says: shade in the open is to be seen well.
const SHADE: f32 = 1.9;

// The sky's light on a face that nothing covers.
fn open_sky(normal: vec3<f32>) -> vec3<f32> {
    let above = sky_light(vec3<f32>(0.0, 1.0, 0.0));
    let beside = sky_light(normalize(vec3<f32>(normal.x + 0.001, 0.25, normal.z)));
    let light = mix(beside, above * 0.55 + beside * 0.45, 0.5 + 0.5 * normal.y) * (0.75 + 0.25 * normal.y);
    // Eyes take some of the blue out of shade.
    return mix(light, vec3<f32>(dot(light, frame.luminance)) * vec3<f32>(1.04, 1.0, 0.98), 0.35) * SHADE;
}

// Light of a level the world keeps, 0..1.
fn block_level(level: f32) -> vec3<f32> {
    return WARM * (squared(level) * level * 1.9 + squared(squared(level * level)) * 0.9);
}

// Minecraft darkens faces by their side, which light does here.
fn face_shade(normal: vec3<f32>, emission: f32) -> f32 {
    let side = abs(normal);
    if emission > 0.0 || max(side.x, max(side.y, side.z)) < 0.98 {
        return 1.0;
    }
    if side.y > 0.98 {
        return select(0.2176, 1.0, normal.y > 0.0);
    }
    return select(0.612, 0.325, side.x > 0.98);
}

fn base_color(albedo: vec3<f32>, shaded_tint: vec3<f32>, normal: vec3<f32>, emission: f32) -> vec3<f32> {
    return min(albedo * shaded_tint / face_shade(normal, emission), vec3<f32>(1.0));
}

// How much a texel of a block that gives light glows itself: a torch's flame and not its handle.
fn glow_of(albedo: vec3<f32>, emission: f32) -> f32 {
    let bright = max(albedo.r, max(albedo.g, albedo.b));
    return emission * smoothstep(0.18, 0.75, bright);
}

// The light at a point when nothing is traced: the levels the world keeps, with the sun where the sky is open.
fn plain_light(normal: vec3<f32>, level: vec2<f32>) -> vec3<f32> {
    let sun = smoothstep(0.86, 0.97, level.y) * max(dot(normal, frame.light_direction), 0.0);
    return deep_light() + block_level(level.x) + open_sky(normal) * squared(level.y) * 0.85 + body_light() * sun;
}

// Fog, haze and water between the camera and `position`.
fn through_air(color: vec3<f32>, position: vec3<f32>) -> vec3<f32> {
    let distance = length(position);
    let direction = position / max(distance, 0.001);
    let engine = vanilla_fog(position);
    if frame.eye_in == 1u {
        let sky = squared(frame.eye_light_smooth.y);
        let around = vec3<f32>(0.012, 0.10, 0.15) * (dot(open_sky(vec3<f32>(0.0, 1.0, 0.0)), frame.luminance) / SHADE * sky * 2.4 + 0.05);
        let left = exp(-distance * vec3<f32>(0.16, 0.052, 0.036));
        return mix(color * left + around * (1.0 - left), around, squared(engine));
    }
    if frame.eye_in != 0u || frame.has_skylight == 0u || frame.blindness > 0.0 || frame.darkness > 0.0 {
        return mix(color, frame.fog_color, engine);
    }
    let far = sky_light(normalize(vec3<f32>(direction.x, max(direction.y, 0.015), direction.z)));
    let haze = (1.0 - exp(-distance * mix(0.0011, 0.006, frame.rain) * fog_amount)) * squared(max(frame.eye_light_smooth.y, 0.25));
    return mix(color, far, max(haze, engine));
}

// Any two directions across `normal`.
fn across(normal: vec3<f32>) -> mat2x3<f32> {
    let other = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(normal.x) > 0.7);
    let side = normalize(cross(normal, other));
    return mat2x3<f32>(side, cross(normal, side));
}

// A block's glow and which way one texel of it leans, in one number: 8 bits each, which a float holds whole.
const MOST_GLOW: f32 = 8.0;
fn keep_detail(normal: vec3<f32>, detail: vec3<f32>, glow: f32) -> f32 {
    let sides = across(normal);
    let lean = round(clamp(vec2<f32>(dot(detail, sides[0]), dot(detail, sides[1])), vec2<f32>(-1.0), vec2<f32>(1.0)) * 127.0) + 127.0;
    return round(sqrt(clamp(glow / MOST_GLOW, 0.0, 1.0)) * 255.0) * 65536.0 + lean.x * 256.0 + lean.y;
}

// Where `uv` and `depth` are, camera-relative.
fn place_of(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let view = frame.projection_inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, max(depth, 1e-7), 1.0);
    return (frame.view_inverse * vec4<f32>(view.xyz / view.w, 0.0)).xyz;
}

// How thick the clouds are at `p`, a place in blocks: flat below and round above, in puffs upon puffs. `high` is how
// far up in them it is, 0..1.
fn cloud_at(p: vec3<f32>, high: f32, cover: f32) -> f32 {
    let large = puffs(vec3<f32>(p.xz * 0.0125, 3.0));
    let needed = cover + 0.30 * high * high;
    if large * 0.60 + 0.40 < needed || high <= 0.0 || high >= 1.0 {
        return 0.0;
    }
    let middle = puffs(vec3<f32>(p.xz * 0.043, 7.0 + p.y * 0.045));
    let small = puffs(vec3<f32>(p.xz * 0.125, 19.0 + p.y * 0.13));
    let shape = large * 0.60 + middle * 0.28 + small * 0.12;
    return clamp((shape - needed) * 7.0, 0.0, 1.0) * smoothstep(0.0, 0.10, high);
}

// The clouds along `direction`: their colour, and how much they hide.
const CLOUD_LOW: f32 = 178.0;
const CLOUD_THICK: f32 = 34.0;
fn clouds(direction: vec3<f32>, steps: i32) -> vec4<f32> {
    let low = CLOUD_LOW - frame.camera_position.y;
    let high = low + CLOUD_THICK;
    if frame.has_skylight == 0u || cloud_amount <= 0.0 || abs(direction.y) < 0.02 {
        return vec4<f32>(0.0);
    }
    let a = low / direction.y;
    let b = high / direction.y;
    let start = max(min(a, b), 0.0);
    // Along the horizon the first of them hide the rest.
    let end = min(max(a, b), start + 150.0);
    if end <= start || start > 1700.0 {
        return vec4<f32>(0.0);
    }
    let cover = mix(0.74, 0.40, clamp(cloud_amount + frame.rain * 0.4, 0.0, 1.0));
    let drift = vec3<f32>(frame.camera_position.x + frame.time * 1.2, 0.0, frame.camera_position.z);
    let each = (end - start) / f32(steps);
    let grain_here = 0.15 + 0.7 * fract(sin(dot(direction, vec3<f32>(1271.7, 3117.3, 1747.1))) * 43758.5 + f32(frame.frame_index % 64u) * 0.61803399);
    let toward = frame.light_direction;
    let facing = max(dot(direction, toward), 0.0);
    // Their edges burn before the sun.
    let phase = 0.34 + 0.75 * pow(facing, 9.0);
    let sky = sky_light(vec3<f32>(0.0, 1.0, 0.0));
    let shade = vec3<f32>(dot(sky, frame.luminance)) * 0.85 + sky * 0.40;
    let sun = body_light();
    var left = 1.0;
    var color = vec3<f32>(0.0);
    for (var i = 0; i < steps; i++) {
        let offset = direction * (start + (f32(i) + grain_here) * each);
        let up = (offset.y - low) / CLOUD_THICK;
        let p = offset + drift;
        let thick = cloud_at(p, up, cover);
        if thick <= 0.0 {
            continue;
        }
        // What lies between here and the light.
        let next = toward * 9.0;
        let before = cloud_at(p + next, min(up + next.y / CLOUD_THICK, 0.999), cover);
        let lit = 0.16 + 0.84 * exp(-(before * 1.9 + thick * 0.35));
        let part = 1.0 - exp(-thick * each * 0.10);
        color += (sun * lit * phase + shade * (0.62 + 0.38 * up)) * part * left;
        left *= 1.0 - part;
        if left < 0.03 {
            break;
        }
    }
    if left > 0.995 {
        return vec4<f32>(0.0);
    }
    let far = exp(-start * 0.0008) * smoothstep(1700.0, 700.0, start);
    return vec4<f32>(color / (1.0 - left), (1.0 - left) * far);
}

// The round sun, or the moon, as something that reflects shows it.
fn body_seen(direction: vec3<f32>) -> vec3<f32> {
    let near = dot(direction, frame.light_direction);
    let disc = smoothstep(0.99868, 0.99892, near);
    return body_light() * (disc * 9.0 + pow(max(near, 0.0), 420.0) * 0.9);
}
