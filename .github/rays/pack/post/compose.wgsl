// LuxLauncher Ray Tracing: the traced light on the world.
override reflections: f32 = 1.0;

fn face_of(at: vec4<f32>) -> vec3<f32> {
    return vec3<f32>(at.xy, sqrt(max(1.0 - dot(at.xy, at.xy), 0.0)) * sign(at.z));
}

// Bounced light at a point, from the points of the smaller picture that lie on the same face.
fn bounced(uv: vec2<f32>, normal: vec3<f32>, distance: f32) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(place));
    let at = uv * vec2<f32>(size) - 0.5;
    let corner = vec2<i32>(floor(at));
    let part = fract(at);
    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var i = 0; i < 4; i++) {
        let step = vec2<i32>(i & 1, i >> 1u);
        let texel = clamp(corner + step, vec2<i32>(0), size - 1);
        let there = textureLoad(place, texel, 0);
        let nearness = mix(1.0 - part, part, vec2<f32>(step));
        let apart = abs(abs(there.z) - distance) / (0.1 + distance * 0.04);
        let weight = (nearness.x * nearness.y + 0.01) * (pow(max(dot(face_of(there), normal), 0.0), 8.0) * exp(-apart) + 0.0001);
        sum += textureLoad(bounce_softer, texel, 0).rgb * weight;
        weights += weight;
    }
    return sum / max(weights, 1e-7);
}

// Torch light and shadows without the grain that is left, over points on the same face.
fn direct(texel: vec2<i32>, depth: f32) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(direct_light));
    let normal = surface_at(texel).normal;
    var sum = vec4<f32>(0.0);
    var weights = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = clamp(texel + vec2<i32>(x, y), vec2<i32>(0), size - 1);
            let apart = abs(textureLoad(scene_depth, at, 0) / depth - 1.0);
            let same = f32(dot(surface_at(at).normal, normal) > 0.9);
            let weight = exp(-f32(x * x + y * y) * 0.6) * max(1.0 - apart * 30.0, 0.0) * same + 0.00001;
            sum += textureLoad(direct_light, at, 0) * weight;
            weights += weight;
        }
    }
    return sum / weights;
}

fn post(input: PostInput) -> vec4<f32> {
    if frame.has_ray_tracing == 0u {
        return input.color;
    }
    let texel = vec2<i32>(input.pixel);
    var color = input.color.rgb;
    let position = view_position(input.uv, max(input.depth, 1e-6));
    let distance = length(position);
    let view = position / max(distance, 0.001);
    let paint = albedo_at(texel);
    let near = 1.0 - smoothstep(0.82, 0.98, max(abs(position.x), abs(position.z)) / max(frame.ray_distance, 1.0));
    if paint.present && input.depth > 0.0 && near > 0.0 {
        let surface = surface_at(texel);
        let normal = surface.normal;
        let glow = surface.data * GLOW;
        let plain = plain_light(normal, paint.light);
        let rays = direct(texel, input.depth);
        var light = bounced(input.uv, normal, distance) * 0.95 + deep_light() * 0.5;
        light += WARM * rays.rgb / vec3<f32>(1.0, 0.76, 0.6) * 1.5;
        // What gives light without being a block of its own, like lava, still counts a little.
        light += block_level(paint.light.x) * 0.22;
        light += body_light() * rays.a * max(dot(normal, frame.light_direction), 0.0);
        var lit = paint.albedo * (mix(plain, light, near) + glow);
        if surface.smoothness > 0.02 && reflections > 0.0 {
            let rough = squared(1.0 - surface.smoothness) * 0.22;
            let sides = across(normal);
            let turn = dither(input.pixel, 3.0) * 2.0 * PI;
            let out = sqrt(dither(input.pixel, 4.0)) * rough;
            let mirror = normalize(reflect(view, normal) + (sides[0] * cos(turn) + sides[1] * sin(turn)) * out);
            let seen = mirrored(position + normal * (0.01 + 0.0012 * distance), mirror, paint.light.y).rgb;
            let along = pow(1.0 - clamp(-dot(view, normal), 0.0, 1.0), 5.0);
            let metal = smoothstep(0.75, 0.9, surface.smoothness);
            let part = mix(0.05 + 0.95 * along, 0.55 + 0.45 * along, metal) * surface.smoothness * reflections * near;
            lit = mix(lit, seen * mix(vec3<f32>(1.0), paint.albedo * 1.25 + 0.05, metal), clamp(part, 0.0, 1.0));
        }
        // What lies thin over a block, such as its outline and cracks, stays where it is.
        let before = through_air(paint.albedo * (plain + glow), position);
        let after = through_air(lit, position);
        color = color * clamp(after / max(before, vec3<f32>(0.0005)), vec3<f32>(0.0), vec3<f32>(60.0));
    }
    // Light in the air, strongest toward the sun.
    let size = vec2<i32>(textureDimensions(shafts));
    let middle = vec2<i32>(input.uv * vec2<f32>(size));
    var air = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            air += textureLoad(shafts, clamp(middle + vec2<i32>(x, y), vec2<i32>(0), size - 1), 0).r;
        }
    }
    let facing = max(dot(view, frame.light_direction), 0.0);
    let phase = 0.10 + 0.55 * pow(facing, 5.0) + dusk() * 0.18;
    let water = select(vec3<f32>(1.0), vec3<f32>(0.15, 0.7, 0.9), frame.eye_in == 1u);
    color += body_light() * water * (air / 25.0) * phase;
    return vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
}
