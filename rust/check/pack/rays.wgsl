// LuxLauncher Ray Tracing: what a ray finds.
const SOLID_AND_MOBS: u32 = RAY_SOLID | RAY_ENTITY;

// Even noise over the screen that moves on each frame, and its own for each `use_of`.
fn dither(pixel: vec2<f32>, use_of: f32) -> f32 {
    let moved = pixel + 5.588238 * f32(frame.frame_index % 64u);
    return fract(52.9829189 * fract(dot(moved, vec2<f32>(0.06711056, 0.00583715))) + use_of * 0.61803399);
}

// The `[[tags]]`, in their order.
const MIRROR: u32 = 1u;
const METAL: u32 = 2u;
const POLISHED: u32 = 4u;
const CLEAR: u32 = 8u;
const STAINED: u32 = 16u;
const ICE: u32 = 32u;
const ORE: u32 = 64u;
const SHINING: u32 = 128u;
const TRIM: u32 = 256u;
const WOOD: u32 = 512u;
const NETHER_ORE: u32 = 1024u;
override glowing: f32 = 1.0;

// How much a texel gives of its own colour: what Minecraft lights, the gems of an ore, and bright concrete and
// terracotta a little.
fn own_glow(albedo: vec3<f32>, emission: f32, tags: u32) -> f32 {
    var glow = glow_of(albedo, emission) * GLOW;
    if (tags & (ORE | SHINING)) != 0u {
        let most = max(albedo.r, max(albedo.g, albedo.b));
        let least = min(albedo.r, min(albedo.g, albedo.b));
        if (tags & ORE) != 0u {
            glow = max(glow, smoothstep(0.35, 0.7, (most - least) / max(most, 0.02)) * smoothstep(0.02, 0.2, most) * 1.0);
        } else {
            glow = max(glow, 0.06 + 0.32 * most);
        }
    }
    return glow * glowing;
}

// A torch or anything else that shines, in a hand, on the ground or on fire.
struct Held {
    position: vec3<f32>,
    level: f32,
    color: vec3<f32>,
}

fn held_light(i: u32) -> Held {
    let kept = frame.dynamic_lights[i];
    var held = Held(kept.xyz, kept.w, vec3<f32>(1.0, 0.66, 0.36));
    if frame.first_person == 1u && dot(kept.xz, kept.xz) < 0.1 && abs(kept.y) < 1.3 {
        // The player's own: at the hand and not before the eyes, so that its shadows are seen. It stays inside the
        // room that a player takes, where no block is.
        let right = frame.view_inverse[0].xyz;
        let flat_right = normalize(vec3<f32>(right.x, 0.0, right.z) + vec3<f32>(1e-5, 0.0, 0.0));
        let hand = select(-1.0, 1.0, (frame.held_item.x != 0u || frame.held_item.y == 0u) == (frame.right_handed == 1u));
        held.position = flat_right * hand * 0.24 + vec3<f32>(0.0, min(kept.y, -0.12), 0.0);
        let item = max(frame.held_item.x, frame.held_item.y);
        if item == 1u {
            held.color = vec3<f32>(0.2, 0.55, 1.0);
        } else if item == 2u {
            held.color = vec3<f32>(1.0, 0.30, 0.20);
        } else if item == 3u {
            held.color = vec3<f32>(0.62, 0.92, 1.0);
        } else if item == 4u {
            held.color = vec3<f32>(0.80, 0.55, 1.0);
        }
    }
    return held;
}

// What a light gives to a face, before anything stands between them.
fn reaches(to: vec3<f32>, level: f32, color: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let distance = max(length(to), 0.05);
    let left = max(1.0 - distance / max(level, 0.001), 0.0);
    let facing = max(dot(normal, to / distance), 0.0);
    return color * left * left * facing * (0.55 + 3.0 / (1.0 + distance * distance * 0.35));
}

// The light of what a ray met, with a ray of its own to the sun.
fn met(hit: RayHit) -> vec3<f32> {
    let base = base_color(hit.albedo.rgb, hit.shaded_tint.rgb, hit.normal, hit.emission);
    var light = deep_light() + block_level(hit.light.x) + open_sky(hit.normal) * squared(hit.light.y) * 0.8;
    let facing = dot(hit.normal, frame.light_direction);
    if facing > 0.0 && hit.light.y > 0.2 && frame.has_skylight == 1u {
        if !trace_any(hit.position + hit.normal * 0.02, frame.light_direction, 160.0) {
            light += body_light() * facing;
        }
    }
    for (var i = 0u; i < min(frame.dynamic_light_count, 4u); i++) {
        let held = held_light(i);
        light += reaches(held.position - hit.position, held.level, held.color, hit.normal);
    }
    return base * (light + own_glow(hit.albedo.rgb, hit.emission, hit.tags));
}

// What lies along a mirrored ray: the world, or the sky with its clouds.
fn mirrored(origin: vec3<f32>, direction: vec3<f32>, sky: f32) -> vec4<f32> {
    let hit = trace_layers(origin, direction, 140.0, SOLID_AND_MOBS);
    if hit.distance >= 0.0 {
        return vec4<f32>(through_air(met(hit), hit.position), 1.0);
    }
    var color = sky_light(direction) + body_seen(direction) * f32(frame.has_skylight);
    let veil = clouds(direction, 12);
    color = mix(color, veil.rgb, veil.a);
    return vec4<f32>(mix(deep_light() * 0.4, color, smoothstep(0.1, 0.6, sky)), 0.0);
}
