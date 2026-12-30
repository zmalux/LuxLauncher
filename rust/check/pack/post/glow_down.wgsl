// LuxLauncher Ray Tracing: bright light spreads a little, and down.
fn post(input: PostInput) -> vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(glow_across));
    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var i = -8; i <= 8; i++) {
        let weight = exp(-f32(i * i) * 0.035);
        let uv = input.uv + vec2<f32>(0.0, texel.y) * f32(i);
        sum += min(textureSampleLevel(glow_across, linear_sampler, uv, 0.0).rgb, vec3<f32>(12.0)) * weight;
        weights += weight;
    }
    return vec4<f32>(sum / weights, 1.0);
}
