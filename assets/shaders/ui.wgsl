@group(0) @binding(0) var atlas:texture_2d<f32>;
@group(0) @binding(1) var linear_s:sampler;
struct U{@builtin(position) pos:vec4f,@location(0) uv:vec2f,@location(1) color:vec4f}
@vertex fn hud(@location(0) p:vec2f,@location(1) uv:vec2f,@location(2) c:vec4f)->U{
    return U(vec4f(p,0.,1.),uv,c);
}
@fragment fn ink(i:U)->@location(0) vec4f{
    let a=textureSample(atlas,linear_s,i.uv).r;
    return vec4f(i.color.rgb,i.color.a*select(a,1.,i.uv.x<0.));
}
