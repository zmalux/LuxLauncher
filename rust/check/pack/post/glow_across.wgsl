// LuxLauncher Ray Tracing: bright light spreads a little, across.
fn post(input: PostInput) -> vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(previous));
    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var i = -8; i <= 8; i++) {
        let weight = exp(-f32(i * i) * 0.035);
        let uv = input.uv + vec2<f32>(texel.x * 4.0, 0.0) * f32(i);
        sum += min(textureSampleLevel(previous, linear_sampler, uv, 0.0).rgb, vec3<f32>(12.0)) * weight;
        weights += weight;
    }
    return vec4<f32>(sum / weights, 1.0);
}
