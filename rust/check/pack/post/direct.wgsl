// LuxLauncher Ray Tracing: the light of the sun or the moon and of the blocks around, each by a ray of its own.
override torchlight: f32 = 1.0;
override softness: f32 = 1.0;

struct RayState {
    light: vec3<f32>,
    water: f32,
}

// On its way to the sun a ray takes the colour of the glass it goes through, and ends at what is solid.
fn ray_step(c: RayCandidate, state: ptr<function, RayState>) -> u32 {
    if !candidate_stops(c) {
        return RAY_PASS;
    }
    if c.layer != RAY_TRANSLUCENT {
        (*state).light = vec3<f32>(0.0);
        return RAY_END;
    }
    if candidate_fluid(c) == 1u {
        (*state).water = 1.0;
        return RAY_PASS;
    }
    if (candidate_tags(c) & CLEAR) == 0u {
        // A pane may come twice, so the least of each colour is what counts.
        let paint = candidate_albedo(c).rgb;
        let most = max(max(paint.r, max(paint.g, paint.b)), 0.05);
        (*state).light = min((*state).light, pow(paint / most, vec3<f32>(1.4)) * mix(0.35, 1.0, most));
    }
    return RAY_PASS;
}

// The spot of light that a surface throws back at the camera, beside what it scatters.
fn glint(solid: Solid, view: vec3<f32>, light: vec3<f32>) -> f32 {
    let facing = dot(solid.detail, light);
    if facing <= 0.0 {
        return 0.0;
    }
    let rough = clamp(squared(1.0 - solid.smoothness), 0.03, 1.0);
    let middle = normalize(light - view);
    let near = max(dot(solid.detail, middle), 0.0);
    let spread = squared(rough);
    let spot = spread / squared(near * near * (spread - 1.0) + 1.0);
    let along = pow(1.0 - max(dot(light, middle), 0.0), 5.0);
    let base = select(0.04, 0.6, solid.metal);
    return min(spot * (base + (1.0 - base) * along) * 0.25 / max(rough, 0.25), 6.0) * facing;
}

fn from_sun(pixel: vec2<f32>, position: vec3<f32>, solid: Solid, view: vec3<f32>) -> vec4<f32> {
    let light = frame.light_direction;
    // Plants let the light through, so what counts for them is how high the sun is.
    let side = abs(solid.normal);
    let plant = max(side.x, max(side.y, side.z)) < 0.98;
    let facing = select(max(dot(solid.detail, light), 0.0), (0.35 + 0.55 * light.y) * clamp(1.0 + dot(solid.detail - solid.normal, light), 0.5, 1.5), plant);
    if frame.has_skylight == 0u || light.y <= 0.0 || (!plant && (facing <= 0.0 || dot(solid.normal, light) <= 0.0)) {
        return vec4<f32>(0.0);
    }
    let away = 0.008 + 0.0012 * length(position);
    let origin = position + select(solid.normal, light * 2.0, plant) * away;
    // Somewhere on the sun, for edges that soften away from what casts them.
    let turn = dither(pixel, 0.0) * 2.0 * PI;
    let out = sqrt(dither(pixel, 1.0)) * 0.014 * softness;
    let sides = across(light);
    let to = normalize(light + (sides[0] * cos(turn) + sides[1] * sin(turn)) * out);
    var state = RayState(vec3<f32>(1.0), 0.0);
    _ = trace_step(origin, to, 256.0, SOLID_AND_MOBS | RAY_TRANSLUCENT, &state);
    if state.water > 0.0 {
        // Under water the light gathers in moving lines.
        let place = origin.xz + fract(frame.camera_position.xz / 256.0) * 256.0;
        let line = 1.0 - abs(puffs(vec3<f32>(place * 0.9, frame.time * 0.5)) + puffs(vec3<f32>(place.yx * 1.3, frame.time * 0.4 + 7.0)) - 1.0);
        state.light *= vec3<f32>(0.42, 0.74, 0.84) * (0.55 + 1.1 * pow(line, 7.0));
    }
    let comes = body_light() * state.light;
    return vec4<f32>(comes * facing, dot(comes, frame.luminance) * select(glint(solid, view, light), 0.0, plant));
}

// How far along `direction` a ray from `origin` enters the block around `center`.
fn block_entry(origin: vec3<f32>, direction: vec3<f32>, center: vec3<f32>) -> f32 {
    let tiny = vec3<f32>(1e-6);
    let inverse = 1.0 / select(direction, tiny, abs(direction) < tiny);
    let near = min((center - 0.5 - origin) * inverse, (center + 0.5 - origin) * inverse);
    return max(max(near.x, near.y), near.z);
}

// Of all the lights near a point, one is chosen by what it would give, and stands for the rest.
fn from_blocks(pixel: vec2<f32>, origin: vec3<f32>, position: vec3<f32>, solid: Solid, view: vec3<f32>) -> vec4<f32> {
    let near = ray_lights_near(position);
    var all_of_them = 0.0;
    var chosen = vec3<f32>(0.0);
    var weight = 0.0;
    var center = vec3<f32>(0.0);
    var in_hand = false;
    var chance = dither(pixel, 2.0);
    let held_ones = min(frame.dynamic_light_count, 6u);
    for (var i = 0u; i < min(near.y, 16u) + held_ones; i++) {
        let held = i < held_ones;
        var source: Held;
        if held {
            source = held_light(i);
        } else {
            let block = ray_light(ray_light_at(near.x + i - held_ones));
            source = Held(block.position, block.level, block.color);
        }
        let gives = reaches(source.position - origin, source.level, source.color, solid.detail);
        let much = dot(gives, vec3<f32>(0.34));
        if much <= 0.0 {
            continue;
        }
        all_of_them += much;
        let share = much / all_of_them;
        if chance < share {
            chance = chance / share;
            chosen = gives;
            weight = much;
            center = source.position;
            in_hand = held;
        } else {
            chance = (chance - share) / max(1.0 - share, 0.0001);
        }
    }
    if all_of_them <= 0.002 {
        return vec4<f32>(0.0);
    }
    let spread = vec3<f32>(dither(pixel, 5.0), dither(pixel, 6.0), dither(pixel, 7.0)) - 0.5;
    let to = center + spread * select(0.25, 0.10, in_hand) - origin;
    let direction = normalize(to);
    // A block ends the ray at its side, and what is held has no block around it.
    let reach = select(block_entry(origin, direction, center) - 0.02, length(to) - 0.02, in_hand);
    if reach > 0.0 && trace_any(origin, direction, reach) {
        return vec4<f32>(0.0);
    }
    let comes = chosen * (all_of_them / weight) * torchlight * 1.5;
    let facing = max(dot(solid.detail, direction), 0.05);
    return vec4<f32>(comes, dot(comes, frame.luminance) / facing * glint(solid, view, direction));
}

fn post(input: PostInput) -> vec4<f32> {
    if frame.has_ray_tracing == 0u {
        return vec4<f32>(0.0);
    }
    let solid = solid_at(vec2<i32>(input.pixel));
    if !solid.present {
        return vec4<f32>(0.0);
    }
    let position = view_position(input.uv, solid.depth);
    if max(abs(position.x), abs(position.z)) > frame.ray_distance {
        return vec4<f32>(0.0);
    }
    let view = normalize(position);
    let origin = position + solid.normal * (0.008 + 0.0012 * length(position));
    // The light on it, and beside it how much of it is thrown right back.
    return from_sun(input.pixel, position, solid, view) + from_blocks(input.pixel, origin, position, solid, view);
}
