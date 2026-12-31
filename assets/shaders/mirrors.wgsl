// Tile bounds match mirrors::lens. Clamp each anisotropic tap independently
// to the edge pixel centre to keep the three feeds completely isolated.
fn rear_tap(p:vec2f,origin:vec2f,size:vec2f)->vec3f{
    let px=origin+clamp(p*size,vec2f(0.5),size-0.5);
    return textureSampleLevel(rear_image,linear_s,px/vec2f(textureDimensions(rear_image)),0.).rgb;
}
fn mirror_surface(pane:vec2f,x:f32)->vec4f{
    let wing=abs(x)>0.45;
    let origin=select(vec2f(0.),vec2f(select(768.,1088.,x>0.),0.),wing);
    let size=select(vec2f(768.,288.),vec2f(320.,208.),wing);
    let uv=select(vec2f(0.215,0.194)+pane*vec2f(0.57,0.45),pane,wing);
    let a=dpdx(uv)*0.25;
    let b=dpdy(uv)*0.25;
    let rear=0.25*(rear_tap(uv+a+b,origin,size)+rear_tap(uv+a-b,origin,size)
        +rear_tap(uv-a+b,origin,size)+rear_tap(uv-a-b,origin,size));
    let tint=vec3f(0.78,0.87,0.94);
    // Keep the rear feed readable at night while compressing headlamp highlights.
    let gain=mix(1.62,1.04,smoothstep(0.05,0.62,g.sun.w));
    var signal=rear*tint*gain;
    if wing && g.climate.x>0.01 {
        let drops=smoothstep(0.67,0.92,noise(pane*vec2f(34.,19.)+x*3.1));
        let wet=drops*g.climate.x*(1.-g.optics.z);
        signal=mix(signal,g.horizon.rgb*1.8,wet*0.36);
    }
    return vec4f(signal/(1.+0.18*max(signal.r,max(signal.g,signal.b)))+vec3f(0.007,0.009,0.013),1.);
}
