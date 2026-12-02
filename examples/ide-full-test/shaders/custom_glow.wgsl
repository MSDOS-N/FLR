// Custom WGSL glow shader asset for IDE ShaderWgsl asset discovery & preview
struct GlowUniform {
    time: f32,
    intensity: f32,
    tint: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u_glow: GlowUniform;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let pulse = 0.65 + 0.35 * sin(u_glow.time * 2.0 + uv.x * 6.283185);
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let rim = smoothstep(0.0, 0.15, edge);
    let color = u_glow.tint.rgb * (pulse * u_glow.intensity + (1.0 - rim) * 0.4);
    return vec4<f32>(color, u_glow.tint.a);
}
