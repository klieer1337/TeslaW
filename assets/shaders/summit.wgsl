// The skyline uses the same camera rotation and linear daylight as the road.
// Keep distant relief in the last sliver of reversed depth, beyond the tiles.
struct RangeVertex {
    @builtin(position) clip: vec4f,
    @location(0) point: vec3f,
    @location(1) normal: vec3f,
    @location(2) cavity: f32,
}
@vertex fn summit(input:Vertex)->RangeVertex {
    var clip=g.relative_vp*vec4f(input.p,0.);
    clip.z=0.00004;
    return RangeVertex(clip,input.p,input.n,input.rgb.x);
}
@fragment fn granite(i:RangeVertex)->@location(0) vec4f{
    let p=i.point;
    let ray=normalize(p);
    let far=smoothstep(2200.,3100.,length(p.xz));
    let coarse=normalize(i.normal);
    // Fold strata across both horizontal axes, keeping vertical rock exposed.
    let plane=vec2f(p.x-p.z*0.41+p.y*0.24,p.y+p.z*0.48+p.x*0.17);
    let plates=textureSample(surfaces,tiled,plane*vec2f(0.0032,0.0011),0);
    let grain=textureSample(surfaces,tiled,plane*vec2f(0.0043,0.0061),1);
    let basin=0.52*noise(plane*0.015)+0.30*noise(plane*0.048)+0.18*noise(plane*0.105);
    let diag=vec3f(plates.r-0.5,grain.r-0.5,plates.g-0.5);
    let n=normalize(coarse+diag*0.9);
    let cover=smoothstep(0.58,0.80,n.y+0.27*(basin-0.5)+0.18*(plates.b-0.5)
            +0.19*smoothstep(430.,1220.,p.y)+0.035*g.air.w);
    let stone=vec3f(0.085,0.098,0.14)*(0.43+0.86*plates.b+0.47*basin);
    let powder=vec3f(0.79,0.85,0.94)*(0.82+grain.b*0.24);
    let base=mix(stone,powder,cover);
    let clear=g.horizon.w;
    let direct=max(0.,dot(n,g.sun.xyz))*mix(0.36,1.,smoothstep(0.61,1.,i.cavity));
    let sky=g.ambient.rgb*(0.39+0.52*n.y)*i.cavity;
    let alpine=base*(sky+g.direct.rgb*(0.34*direct));
    let air=haze(ray);
    let lift=smoothstep(0.01,0.30,ray.y);
    let fog_factor=exp2(-max(g.air.x-0.003,0.)*158.);
    let transmission=mix(0.14,0.895,lift)*mix(0.87,1.,clear)*fog_factor;
    let mist=0.86+0.14*smoothstep(0.04,0.27,ray.y+0.07*basin);
    return vec4f(mix(air,alpine,transmission*mist*(1.-0.10*far))+beam_mist(ray,100.),1.);
}
