// LuxLauncher Ray Tracing: bounced light evened out over a face, and not past its edges.
const STEP: i32 = 1;

fn post(input: PostInput) -> vec4<f32> {
    let texel = vec2<i32>(input.pixel);
    let here = textureLoad(place, texel, 0);
    let size = vec2<i32>(textureDimensions(bounced_light));
    if frame.has_ray_tracing == 0u || here.z == 0.0 {
        return vec4<f32>(0.0);
    }
    let normal = vec3<f32>(here.xy, sqrt(max(1.0 - dot(here.xy, here.xy), 0.0)) * sign(here.z));
    var sum = vec4<f32>(0.0);
    var weights = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let at = clamp(texel + vec2<i32>(x, y) * STEP, vec2<i32>(0), size - 1);
            let other = textureLoad(place, at, 0);
            let facing = vec3<f32>(other.xy, sqrt(max(1.0 - dot(other.xy, other.xy), 0.0)) * sign(other.z));
            let apart = abs(abs(other.z) - abs(here.z)) / (0.12 + abs(here.z) * 0.04);
            let weight = exp(-f32(x * x + y * y) * 0.22) * pow(max(dot(normal, facing), 0.0), 16.0) * exp(-apart);
            sum += textureLoad(bounced_light, at, 0) * weight;
            weights += weight;
        }
    }
    return sum / max(weights, 0.0001);
}
