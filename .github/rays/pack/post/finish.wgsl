// LuxLauncher Ray Tracing: the picture with its glow.
fn post(input: PostInput) -> vec4<f32> {
    let glow = textureSampleLevel(glow_down, linear_sampler, input.uv, 0.0).rgb;
    return vec4<f32>(mix(input.color.rgb, glow, 0.07) + max(glow - 1.2, vec3<f32>(0.0)) * 0.10, 1.0);
}
