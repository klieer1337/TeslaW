@group(0) @binding(0) var hdr:texture_2d<f32>;
@group(0) @binding(1) var linear_s:sampler;
@group(0) @binding(2) var<uniform> opts:vec4f;
@group(0) @binding(3) var inner:texture_2d<f32>;
@group(0) @binding(4) var middle:texture_2d<f32>;
@group(0) @binding(5) var outer:texture_2d<f32>;
struct Out{@builtin(position) clip:vec4f,@location(0) uv:vec2f}
@vertex fn screen(@builtin(vertex_index) id:u32)->Out{
    let q=vec2f(f32((id<<1u)&2u),f32(id&2u));
    return Out(vec4f(q*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.),q);
}
fn sample_hdr(p:vec2f)->vec3f{return textureSampleLevel(hdr,linear_s,p,0.).xyz;}
fn luma(c:vec3f)->f32{return dot(c,vec3f(0.299,0.587,0.114));}
// Preserve the hue of saturated lamps. Soft onset and a bounded peak
// keep isolated glints from pulsing as they cross the sampling grid.
fn highlights(c:vec3f)->vec3f{
    let peak=max(c.r,max(c.g,c.b));
    let excess=max(0.,peak-0.82)*smoothstep(0.82,1.56,peak);
    let limit=mix(5.,9.,smoothstep(1.,3.,c.r-max(c.g,c.b)));
    return c*(min(limit,excess)/max(0.82,peak));
}
@fragment fn bright(i:Out)->@location(0) vec4f{
    let a=1./vec2f(textureDimensions(hdr));
    let b=a*vec2f(1.,-1.);
    let p=i.uv;
    let c=highlights(sample_hdr(p+a))+highlights(sample_hdr(p-a))
        +highlights(sample_hdr(p+b))+highlights(sample_hdr(p-b));
    return vec4f(c*0.25,1.);
}
@fragment fn downsample(i:Out)->@location(0) vec4f{
    let a=1.35/vec2f(textureDimensions(hdr));
    let b=a*vec2f(1.,-1.);
    let x=vec2f(a.x,0.);
    let y=vec2f(0.,a.y);
    let p=i.uv;
    let corners=sample_hdr(p+a)+sample_hdr(p-a)+sample_hdr(p+b)+sample_hdr(p-b);
    let sides=sample_hdr(p+x)+sample_hdr(p-x)+sample_hdr(p+y)+sample_hdr(p-y);
    // Mild horizontal lens diffusion from visible HDR sources only.
    // The symmetric kernel has zero centroid offset at both pyramid levels.
    let skirt=sample_hdr(p+2.6*x)+sample_hdr(p-2.6*x);
    let far=sample_hdr(p+5.1*x)+sample_hdr(p-5.1*x);
    return vec4f((sample_hdr(p)*4.+2.*sides+corners+1.15*skirt+0.35*far)/19.,1.);
}
// Estimate the tangent to the edge, then reject long samples that
// cross into a different luminance range (thin lines and speculars).
fn fxaa(p:vec2f,step_uv:vec2f)->vec3f{
    let c=sample_hdr(p);
    let cross_uv=step_uv*vec2f(1.,-1.);
    let nw=luma(sample_hdr(p-step_uv));
    let ne=luma(sample_hdr(p+cross_uv));
    let sw=luma(sample_hdr(p-cross_uv));
    let se=luma(sample_hdr(p+step_uv));
    let lo=min(luma(c),min(min(nw,ne),min(sw,se)));
    let hi=max(luma(c),max(max(nw,ne),max(sw,se)));
    if hi-lo<max(0.012,hi*0.095){return c;}
    let grad=vec2f(sw+se-nw-ne,nw+sw-ne-se);
    let reduce=max(0.006,(nw+ne+sw+se)*0.03125);
    let dir=step_uv*clamp(grad/(min(abs(grad.x),abs(grad.y))+reduce),vec2f(-7.),vec2f(7.));
    let short=0.5*(sample_hdr(p-dir/6.)+sample_hdr(p+dir/6.));
    let wide=short*0.5+0.25*(sample_hdr(p-dir*0.5)+sample_hdr(p+dir*0.5));
    // Thin wires have similar corners on opposite sides. A tangent
    // alone misses those peaks. Blend a bounded fraction of the four
    // diagonal taps on isolated highlights, retaining wider silhouettes.
    let edge=select(wide,short,luma(wide)<lo||luma(wide)>hi);
    let contrast=abs(luma(c)-0.25*(nw+ne+sw+se))/max(hi-lo,0.01);
    let subpixel=smoothstep(0.52,1.,contrast)*0.34;
    let diagonals=0.25*(sample_hdr(p-step_uv)+sample_hdr(p+step_uv)
        +sample_hdr(p-cross_uv)+sample_hdr(p+cross_uv));
    return mix(mix(c,edge,0.88),diagonals,subpixel);
}
fn resolve(p:vec2f,texel:vec2f)->vec3f{
    if opts.x<0.5 {return sample_hdr(p);}
    if opts.w<1.01 {return fxaa(p,texel);}
    // Integrate in linear HDR, before tone mapping. At 2x each tap hits
    // one source pixel centre. Fractional scales use bilinear weights.
    let a=texel*opts.w*0.25;
    let b=a*vec2f(1.,-1.);
    return 0.25*(sample_hdr(p+a)+sample_hdr(p-a)+sample_hdr(p+b)+sample_hdr(p-b));
}
@fragment fn grade(i:Out)->@location(0) vec4f{
    let p=i.uv;
    let texel=1./vec2f(textureDimensions(hdr));
    var color=resolve(p,texel);
    if(opts.y>0.5){
        color+=textureSampleLevel(inner,linear_s,p,0.).rgb*0.052
            +textureSampleLevel(middle,linear_s,p,0.).rgb*0.074
            +textureSampleLevel(outer,linear_s,p,0.).rgb*0.119;
    }
    let v=(p-0.5)*vec2f(1.,0.82);
    let x=max(color,vec3f(0.))*opts.z*(1.-dot(v,v)*0.47);
    let mapped=clamp(x*(2.51*x+0.03)/(x*(2.43*x+0.59)+0.14),vec3f(0.),vec3f(1.));
    return vec4f(pow(mapped,vec3f(1./2.2)),1.);
}
