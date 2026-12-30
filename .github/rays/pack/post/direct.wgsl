// LuxLauncher Ray Tracing: a ray to the sun or the moon, and two to blocks that give light. rgb is what those give,
// and alpha how much of the sun a point sees.
override torchlight: f32 = 1.0;

fn toward_sun(pixel: vec2<f32>, origin: vec3<f32>, normal: vec3<f32>, sky: f32) -> f32 {
    let light = frame.light_direction;
    if frame.has_skylight == 0u || light.y <= 0.01 || sky < 0.05 || dot(normal, light) <= 0.0 {
        return 0.0;
    }
    // Somewhere on the sun, for edges that soften away from what casts them.
    let turn = dither(pixel, 0.0) * 2.0 * PI;
    let out = sqrt(dither(pixel, 1.0)) * 0.018;
    let sides = across(light);
    let to = normalize(light + (sides[0] * cos(turn) + sides[1] * sin(turn)) * out);
    return select(1.0, 0.0, trace_any_layers(origin, to, 256.0, SOLID_AND_MOBS));
}

// How far along `direction` a ray from `origin` enters the block around `center`.
fn block_entry(origin: vec3<f32>, direction: vec3<f32>, center: vec3<f32>) -> f32 {
    let tiny = vec3<f32>(1e-6);
    let inverse = 1.0 / select(direction, tiny, abs(direction) < tiny);
    let near = min((center - 0.5 - origin) * inverse, (center + 0.5 - origin) * inverse);
    return max(max(near.x, near.y), near.z);
}

fn strength(source: RayLight, origin: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let to = source.position - origin;
    let distance = max(length(to), 0.05);
    let left = max(1.0 - distance / max(source.level, 0.001), 0.0);
    let facing = max(dot(normal, to / distance), 0.0);
    return source.color * left * left * facing * (0.55 + 3.0 / (1.0 + distance * distance * 0.35));
}

// Of all the lights near a point, two are chosen by what they would give, and stand for the rest.
fn from_blocks(pixel: vec2<f32>, origin: vec3<f32>, position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let near = ray_lights_near(position);
    var all_of_them = 0.0;
    for (var i = 0u; i < min(near.y, 24u); i++) {
        all_of_them += dot(strength(ray_light(ray_light_at(near.x + i)), origin, normal), vec3<f32>(0.34));
    }
    if all_of_them <= 0.002 {
        return vec3<f32>(0.0);
    }
    var light = vec3<f32>(0.0);
    for (var ray = 0; ray < 2; ray++) {
        var left = (f32(ray) + dither(pixel, 2.0 + f32(ray))) * 0.5 * all_of_them;
        for (var i = 0u; i < min(near.y, 24u); i++) {
            let source = ray_light(ray_light_at(near.x + i));
            let gives = strength(source, origin, normal);
            let weight = dot(gives, vec3<f32>(0.34));
            left -= weight;
            if left <= 0.0 && weight > 0.0 {
                let spread = vec3<f32>(dither(pixel, 5.0), dither(pixel, 6.0), dither(pixel, 7.0)) - 0.5;
                let to = source.position + spread * 0.25 - origin;
                let direction = normalize(to);
                let reach = block_entry(origin, direction, source.position) - 0.02;
                if reach <= 0.0 || !trace_any(origin, direction, reach) {
                    light += gives * (all_of_them / weight) * 0.5;
                }
                break;
            }
        }
    }
    return light * torchlight;
}

fn post(input: PostInput) -> vec4<f32> {
    let texel = vec2<i32>(input.pixel);
    if frame.has_ray_tracing == 0u || input.depth == 0.0 {
        return vec4<f32>(0.0);
    }
    let surface = albedo_at(texel);
    let position = view_position(input.uv, input.depth);
    if !surface.present || max(abs(position.x), abs(position.z)) > frame.ray_distance {
        return vec4<f32>(0.0);
    }
    let normal = surface_at(texel).normal;
    let origin = position + normal * (0.008 + 0.0012 * length(position));
    let sun = toward_sun(input.pixel, origin, normal, surface.light.y);
    return vec4<f32>(from_blocks(input.pixel, origin, position, normal), sun);
}
