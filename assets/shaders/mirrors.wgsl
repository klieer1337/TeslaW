// Integrate the live feed over a projected pixel of each pane.
fn mirror_surface(uv:vec2f)->vec4f{
    let a=dpdx(uv)*0.25;
    let b=dpdy(uv)*0.25;
    let rear=0.25*(textureSampleLevel(rear_image,linear_s,uv+a+b,0.).rgb
        +textureSampleLevel(rear_image,linear_s,uv+a-b,0.).rgb
        +textureSampleLevel(rear_image,linear_s,uv-a+b,0.).rgb
        +textureSampleLevel(rear_image,linear_s,uv-a-b,0.).rgb);
    let tint=vec3f(0.78,0.87,0.94);
    // Keep the rear feed readable at night while compressing headlamp highlights.
    let gain=mix(1.62,1.04,smoothstep(0.05,0.62,g.sun.w));
    let signal=rear*tint*gain;
    return vec4f(signal/(1.+0.18*max(signal.r,max(signal.g,signal.b)))+vec3f(0.007,0.009,0.013),1.);
}
