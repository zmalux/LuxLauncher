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

// Direct light without the grain that is left, over points on the same face.
fn direct(texel: vec2<i32>, solid: Solid) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(direct_light));
    let here = textureLoad(scene_surface, texel, 0);
    var sum = vec4<f32>(0.0);
    var weights = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = clamp(texel + vec2<i32>(x, y), vec2<i32>(0), size - 1);
            let apart = abs(solid_depth(at) / solid.depth - 1.0);
            let same = f32(alike(textureLoad(scene_surface, at, 0), here));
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
    let solid = solid_at(texel);
    let position = view_position(input.uv, max(solid.depth, 1e-6));
    let distance = length(position);
    let view = position / max(distance, 0.001);
    let near = 1.0 - smoothstep(0.82, 0.98, max(abs(position.x), abs(position.z)) / max(frame.ray_distance, 1.0));
    if solid.present && near > 0.0 {
        let normal = solid.normal;
        let plain = plain_light(normal, solid.light);
        let straight = direct(texel, solid);
        // What leans up sees more of the sky, and what lies deep less of everything.
        let around = solid.open * (1.0 + 0.85 * (solid.detail.y - normal.y));
        var light = (bounced(input.uv, normal, distance) * 0.9 + deep_light() * 0.5) * around + straight.rgb;
        // Light that came around more corners than a ray follows.
        light += open_sky(normal) * squared(solid.light.y) * 0.10 * solid.open;
        // What gives light without being a block of its own, like lava, still counts a little.
        light += block_level(solid.light.x) * 0.14;
        var lit = solid.albedo * (mix(plain, light, near) + solid.glow);
        // The spot of the sun or a torch on it, in the colour of its light, and of the metal it is on.
        let hue = straight.rgb / max(dot(straight.rgb, frame.luminance), 0.001);
        lit += min(hue, vec3<f32>(3.0)) * straight.a * select(vec3<f32>(1.0), solid.albedo * 1.15 + 0.12, solid.metal) * near;
        let shines = smoothstep(0.46, 0.62, solid.smoothness);
        if shines > 0.0 && reflections > 0.0 {
            // Each texel throws it its own way, a wet block's roughly and that of metal, mirrors and polished stone sharply.
            let rough = squared(1.0 - solid.smoothness) * 0.2;
            let sides = across(solid.detail);
            let turn = dither(input.pixel, 3.0) * 2.0 * PI;
            let out = sqrt(dither(input.pixel, 4.0)) * rough;
            var mirror = normalize(reflect(view, solid.detail) + (sides[0] * cos(turn) + sides[1] * sin(turn)) * out);
            mirror = normalize(mirror + normal * max(0.02 - dot(mirror, normal), 0.0));
            let seen = mirrored(position + normal * (0.01 + 0.0012 * distance), mirror, solid.light.y).rgb;
            let along = pow(1.0 - clamp(-dot(view, solid.detail), 0.0, 1.0), 4.0);
            let metal = f32(solid.metal);
            let whole = smoothstep(0.96, 1.0, solid.smoothness) * metal;
            let stone = (0.05 + 0.42 * squared(solid.smoothness)) * (1.0 - along) + along;
            let part = mix(mix(stone * solid.smoothness, 0.62 + 0.38 * along, metal), 0.97, whole) * shines * reflections * near;
            let paint = mix(mix(vec3<f32>(1.0), solid.albedo * 1.15 + 0.12, metal), vec3<f32>(1.0), whole);
            lit = mix(lit, seen * paint, clamp(part, 0.0, 1.0));
        }
        // What lies thin over a block, such as its outline and cracks, stays where it is.
        let before = through_air(solid.albedo * (plain + solid.glow), position);
        let after = through_air(lit, position);
        let change = clamp(after / max(before, vec3<f32>(0.0005)), vec3<f32>(0.0), vec3<f32>(60.0));
        let front = translucent_surface_at(texel);
        if front.present {
            // Through water and glass, by how much of it they let through.
            let water = front.data < 0.0;
            let through = abs(front.data) * select(vec3<f32>(1.0), vec3<f32>(0.62, 1.0, 1.05), water);
            let behind = textureLoad(opaque_color, texel, 0).rgb;
            color = color + behind * (change - 1.0) * through;
        } else {
            color = color * change;
        }
    }
    // Light in the air, strongest toward the sun.
    let whole_way = length(view_position(input.uv, max(input.depth, 1e-6)));
    let size = vec2<i32>(textureDimensions(shafts));
    let middle = vec2<i32>(input.uv * vec2<f32>(size));
    var air = 0.0;
    var alike = 0.0;
    let far = min(whole_way, min(frame.ray_distance, 96.0));
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let one = textureLoad(shafts, clamp(middle + vec2<i32>(x, y), vec2<i32>(0), size - 1), 0).rg;
            let weight = exp(-abs(one.g - far) / (0.5 + far * 0.08)) + 0.0001;
            air += one.r * weight;
            alike += weight;
        }
    }
    let facing = max(dot(view, frame.light_direction), 0.0);
    let phase = 0.06 + 0.34 * pow(facing, 7.0) + dusk() * 0.10;
    let water = select(vec3<f32>(1.0), vec3<f32>(0.15, 0.7, 0.9), frame.eye_in == 1u);
    color += body_light() * water * (air / alike) * phase;
    return vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
}
