// Stable branch orientation in world space, including both sun cascades.
struct ConiferVertex {
    @location(0) p:vec3f, @location(1) n:vec3f, @location(2) tint:vec3f,
    @location(3) props:vec4f, @location(4) uv:vec2f,
    @location(5) root:vec4f, @location(6) variation:vec4f,
}
fn mesh_weight(root:vec4f,r:vec4f)->f32{
    if r.w>=0. || g.instruments.y<0.5 {return 0.;}
    let d=distance(g.car.xz,root.xz);
    return 1.-smoothstep(47.+r.y*8.,72.+r.y*7.,d);
}
fn tree_dither(pixel:vec2f)->f32 {
    return fract(52.982*fract(dot(floor(pixel),vec2f(0.06711056,0.00583715))));
}
fn conifer_vertex(i:ConiferVertex,m:mat4x4f)->Vary{
    let r=i.variation;
    let weight=mesh_weight(i.root,r);
    if weight<=0. {return Vary(vec4f(0.,0.,-1.,1.),vec3f(0.),vec3f(0.,1.,0.),vec3f(0.),vec4f(0.),vec2f(0.),vec3f(0.));}
    let turn=(r.x-0.5)*6.2831853;
    let rot=mat2x2f(cos(turn),sin(turn),-sin(turn),cos(turn));
    let phase=g.eye.w*(0.62+0.055*g.air.y)+dot(i.root.xz,vec2f(0.29,0.11));
    let flex=sin(phase)*g.air.y*0.0016;
    let lean=vec2f((r.z-0.5)*0.041+flex,(r.x-0.5)*0.034);
    let taper=0.78+0.36*abs(r.w);
    let radial=rot*i.p.xz*taper+lean*(i.p.y*i.p.y);
    let world=i.root.xyz+vec3f(radial.x,i.p.y,radial.y)*i.root.w;
    let direction=rot*i.n.xz;
    let n=normalize(vec3f(direction.x,i.n.y*taper,direction.y));
    let tint=i.tint*(0.88+0.29*r.z);
    let uv=select(i.uv,vec2f(i.uv.x,1.-i.uv.y),r.x<0.5);
    return Vary(m*vec4f(world,1.),world,n,tint,vec4f(weight,r.y,i.props.z,i.p.y),uv,i.p);
}
@vertex fn conifer(i:ConiferVertex)->Vary{return conifer_vertex(i,g.vp);}
@vertex fn conifer0(i:ConiferVertex)->Vary{return conifer_vertex(i,g.near_sun);}
@vertex fn conifer1(i:ConiferVertex)->Vary{return conifer_vertex(i,g.far_sun);}
@fragment fn branch_cut(i:Vary){
    let a=textureSample(bough_tex,linear_s,i.uv).a;
    if (i.props.z==15. && a<0.40) || tree_dither(i.clip.xy)>=i.props.x {discard;}
}
@fragment fn needles(i:Vary)->@location(0) vec4f{
    let leaf=textureSampleBias(bough_tex,linear_s,i.uv,-0.32);
    let wood=textureSample(surfaces,tiled,i.uv,2);
    if (i.props.z==15. && leaf.a<0.40) || tree_dither(i.clip.xy)>=i.props.x || obscures_inspection(i.p) {discard;}
    var n=normalize(i.n);
    let v=normalize(g.eye.xyz-i.p);
    let ambient=g.ambient.rgb*1.14;
    let light=g.direct.rgb*0.30;
    let sun=shadow(i.p+g.sun.xyz*0.026);
    var albedo=vec3f(0.);
    if i.props.z==14. {
        let tangent=normalize(cross(n,vec3f(0.,1.,0.)));
        n=normalize(n+tangent*(wood.r-0.5)*1.1+vec3f(0.,wood.g-0.5,0.));
        let frost=smoothstep(0.59,0.89,wood.z+0.09*n.x+g.air.w*0.08);
        let collar=1.-smoothstep(0.032,0.064,i.object.y+0.02*(wood.b-0.5));
        albedo=mix(vec3f(0.138,0.084,0.058)*(wood.z*2.),vec3f(0.42,0.47,0.53),frost);
        albedo=mix(albedo,vec3f(0.78,0.84,0.93),collar);
    }else{
        let snow=smoothstep(0.155,0.56,leaf.g+0.105*g.air.w+0.05*i.props.y);
        let green=leaf.rgb*vec3f(0.43,0.58,0.66)+vec3f(0.007,0.014,0.014);
        let cap=mix(vec3f(0.31,0.38,0.43),vec3f(0.97,1.,1.05),leaf.g);
        albedo=mix(green,cap,snow);
        let rim=pow(1.-abs(dot(v,n)),3.)*snow;
        albedo+=vec3f(0.12,0.15,0.18)*rim;
    }
    let lighting=ambient*(0.57+0.43*n.y)+light*(0.12+max(0.,dot(n,g.sun.xyz))*0.88)*sun+headlight(i.p);
    let vertical=mix(0.48,1.16,smoothstep(0.04,0.68,i.object.y));
    let transmission=max(0.,dot(-v,g.sun.xyz));
    let back=light*sun*(0.27*transmission*transmission)*max(0.,-dot(n,g.sun.xyz));
    let value=albedo*i.rgb*(lighting+back)*vertical;
    return vec4f(fog(value,i.p),1.);
}
