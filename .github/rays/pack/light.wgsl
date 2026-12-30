// LuxLauncher Ray Tracing: what light reaches each point. rgb is what torches and other blocks
// give, and alpha how much of the sun or the moon it sees.
override shadows: f32 = 0.65;
override softness: f32 = 0.5;
override torches: f32 = 0.7;

const REACH: f32 = 256.0;

// The face a point is on, from the points beside it that are the nearest in depth.
fn face(uv: vec2<f32>, position: vec3<f32>) -> vec3<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(scene_depth));
    let x = vec2<f32>(texel.x, 0.0);
    let y = vec2<f32>(0.0, texel.y);
    let right = view_position(uv + x, depth_at(uv + x)) - position;
    let left = position - view_position(uv - x, depth_at(uv - x));
    let down = view_position(uv + y, depth_at(uv + y)) - position;
    let up = position - view_position(uv - y, depth_at(uv - y));
    let along = select(left, right, dot(right, right) < dot(left, left));
    let across = select(up, down, dot(down, down) < dot(up, up));
    let normal = normalize(cross(along, across));
    return select(normal, -normal, dot(normal, position) > 0.0);
}

// Interleaved gradient noise: the pass after this one evens it out.
fn noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

// How far along `direction` a ray from `origin` enters the block around `center`.
fn block_entry(origin: vec3<f32>, direction: vec3<f32>, center: vec3<f32>) -> f32 {
    let tiny = vec3<f32>(1e-6);
    let inverse = 1.0 / select(direction, tiny, abs(direction) < tiny);
    let near = min((center - 0.5 - origin) * inverse, (center + 0.5 - origin) * inverse);
    return max(max(near.x, near.y), near.z);
}

// 0 where the sun or the moon is hidden from `origin`.
fn from_the_sky(pixel: vec2<f32>, origin: vec3<f32>, normal: vec3<f32>, sky: f32) -> f32 {
    let light = frame.light_direction;
    if shadows <= 0.0 || frame.dimension != 0 || light.y <= 0.02 || sky < 0.05 {
        return 1.0;
    }
    if dot(normal, light) <= 0.0 {
        return 0.0;
    }
    // Somewhere on a disc a little larger than the sun, for edges that soften with distance.
    let turn = noise(pixel) * 6.2831853;
    let far = sqrt(noise(pixel.yx + 17.0)) * 0.03 * softness;
    let side = normalize(cross(light, vec3<f32>(0.0, 0.0, 1.0)));
    let other = cross(light, side);
    let to = normalize(light + (side * cos(turn) + other * sin(turn)) * far);
    return select(1.0, 0.0, trace_any_layers(origin, to, REACH, RAY_SOLID | RAY_ENTITY));
}

fn from_blocks(origin: vec3<f32>, position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var light = vec3<f32>(0.0);
    if torches <= 0.0 {
        return light;
    }
    let near = ray_lights_near(position);
    for (var i = 0u; i < near.y; i++) {
        let source = ray_light(ray_light_at(near.x + i));
        let to = source.position - origin;
        let distance = max(length(to), 0.001);
        let direction = to / distance;
        let facing = dot(normal, direction);
        let left = 1.0 - distance / max(source.level, 0.001);
        // What would not be seen is not worth a ray.
        if left <= 0.05 || facing <= 0.0 {
            continue;
        }
        let reach = block_entry(origin, direction, source.position) - 0.01;
        if reach > 0.0 && trace_any(origin, direction, reach) {
            continue;
        }
        light += source.color * left * left * facing;
    }
    return light;
}

fn post(input: PostInput) -> vec4<f32> {
    if frame.has_ray_tracing == 0u || input.depth == 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let position = view_position(input.uv, input.depth);
    if max(abs(position.x), abs(position.z)) > frame.ray_distance {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let surface = surface_at(vec2<i32>(input.pixel));
    var normal = surface.normal;
    var sky = surface.data;
    if !surface.present {
        normal = face(input.uv, position);
        sky = frame.eye_light_smooth.y;
    }
    let origin = position + normal * (0.01 + 0.001 * length(position));
    let seen = from_the_sky(input.pixel, origin, normal, sky);
    return vec4<f32>(from_blocks(origin, position, normal), seen);
}
