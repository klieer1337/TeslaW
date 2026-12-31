// The glass and linkage share an inclined coordinate system in metres.
// model.z = -1.25 + up / 1.08. All work happens before the body transform.
@group(2) @binding(0) var backdrop:texture_2d<f32>;
@group(2) @binding(1) var film_sampler:sampler;

fn wiper_pose()->f32{
    return 0.5-0.5*cos(6.2831853*g.wipe.x/max(0.001,g.wipe.y));
}
fn pane_point(q:vec2f)->vec3f{
    let t=clamp(q.y*(10./1.08),0.,10.9999);
    let j=u32(t);
    let profile=mix(g.curve[j].xy,g.curve[j+1u].xy,fract(t));
    return vec3f(q.x,profile.x-profile.y*q.x*q.x+0.24*min(0.,q.y),q.y/1.08-1.25);
}
fn edge_z(x:f32)->f32{
    return -1.2634+x*x*(0.300+0.14*x*x);
}
fn track_angles(r:f32,id:u32)->vec2f{
    let span=select(g.cut.xy,g.cut.zw,id==1u);
    let index=clamp((r-span.x)/(span.y-span.x)*24.,0.,23.99999);
    let k=u32(index);
    let angles=mix(g.rest[k],g.rest[k+1u],fract(index));
    return select(angles.xy,angles.zw,id==1u);
}
fn blade(v:Vertex)->Vary{
    let id=u32(v.props.w);
    let path=g.arcs[id];
    let a=track_angles(length(v.p.xz),id).y*wiper_pose();
    let dir=vec2f(cos(a),sin(a));
    let cross_axis=vec2f(-dir.y,dir.x);
    let q=path.xy+dir*v.p.x+cross_axis*v.p.z;
    let base=pane_point(q);
    let along=normalize(pane_point(q+dir*0.006)-base);
    let across=normalize(pane_point(q+cross_axis*0.006)-base);
    let up=normalize(cross(across,along));
    // The root of each arm emerges from below the bonnet as the
    // motor turns. Lower the shank within the recessed plenum.
    let inset=base.z-edge_z(base.x);
    let recess=0.022*(1.-smoothstep(-0.045,-0.005,inset));
    let object=base+up*(v.p.y-recess);
    let norm=normalize(along*v.n.x+up*v.n.y+across*v.n.z);
    let p=(g.models[0]*vec4f(object,1.)).xyz;
    let n=(g.models[0]*vec4f(norm,0.)).xyz;
    return Vary(g.relative_vp*vec4f(p,1.),p,n,v.rgb,vec4f(v.props.xy,0.,0.),v.uv,object);
}
// Solve the harmonic motor motion for the most recent crossing of this
// point. Include the last return stroke during intermittent operation.
fn since_blade(q:vec2f,id:u32)->vec4f{
    let path=g.arcs[id];
    let span=select(g.cut.xy,g.cut.zw,id==1u);
    let d=q-path.xy;
    let r=length(d);
    // Angle at rest depends on radius. The driver blade follows the
    // curved sill and the passenger blade sits on a cranked offset arm.
    let angles=track_angles(r,id);
    let a=(atan2(d.y,d.x)-angles.x)/angles.y;
    let enter=acos(clamp(1.-2.*a,-1.,1.))/6.2831853;
    let outward=g.wipe.y*enter;
    let back=g.wipe.y-outward;
    let now=g.wipe.x;
    var age=g.wipe.z+enter*g.wipe.w;
    var flux=g.exposure.x+enter*g.exposure.z;
    if g.wipe.y>0. && now>=outward {
        age=now-select(outward,back,now>=back);
        flux=g.exposure.y*age/max(now,0.0001);
    }
    let dr=min(r-span.x,span.y-r);
    let edge=min(dr,min(a,1.-a)*r);
    let mask=smoothstep(-0.002,0.003,edge);
    let lip=(1.-smoothstep(0.001,0.013,abs(edge)))*smoothstep(0.,0.008,dr+0.009);
    return vec4f(mix(15.,age,mask),lip,r,mix(15.,flux,mask));
}
// A rounded, anti-aliased droplet. Return the height and the two
// components of its surface slope projected into the camera plane.
// The analytic slope avoids square 2x2 derivative highlights.
fn drop_lens(q:vec2f,scale:f32,slide:f32)->vec3f{
    let grid=q*scale;
    let dx=dpdx(grid);
    let dy=dpdy(grid);
    let width=max(0.002,0.5*(length(dx)+length(dy)));
    let cell=floor(grid);
    let seed=hash(cell);
    let r=0.052+0.151*seed*seed;
    let flow=slide*smoothstep(0.54,0.91,seed);
    let center=vec2f(0.5)+(vec2f(hash(cell+1.1),hash(cell+6.9))-0.5)*0.51;
    let delta=fract(grid)-center;
    let st=vec2f(delta.x,delta.y*(1.-0.38*flow));
    let dist=length(st);
    let footprint=0.58*width;
    let h=1.-smoothstep(max(0.,r*0.36-footprint),r+footprint,dist);
    let mask=h*smoothstep(0.16,0.51,seed)*min(1.,r*1.52/width);
    let grad=st*vec2f(1.,1.-0.38*flow)/max(r,0.001);
    let slope=vec2f(dot(dx,grad),dot(dy,grad))/width;
    let streak=flow*(1.-smoothstep(0.,0.046+footprint,abs(delta.x)))
        *smoothstep(0.,0.23,delta.y)*(1.-smoothstep(0.25,0.42,delta.y));
    return vec3f(mask+0.13*streak,mask*slope);
}
// Project through the actual glass triangles. Pillars, dashboard, blades
// and rear-view mirror have already populated the depth buffer.
@fragment fn pane_film(i:Vary)->@location(0) vec4f{
    if round(i.uv.y)!=1. {discard;}
    let q=vec2f(i.object.x,(i.object.z+1.25)*1.08);
    let left=since_blade(q,0u);
    let right=since_blade(q,1u);
    let age=min(left.x,right.x);
    let gain=min(1.,g.climate.x*(0.93+0.012*abs(g.motion.x)));
    let rain=g.climate.z>0.;
    // The weather preset specifies a flux. Only accumulated snow is visible.
    // The last sweep limits how much has had time to return inside its arc.
    let water=smoothstep(0.015,0.67,g.climate.x)*smoothstep(0.,0.65,g.climate.z);
    let density=max(g.optics.w,water);
    let fresh=1.-exp2(-max(0.,min(left.w,right.w)-0.045*gain)*1.18);
    let ridge=max(left.y*smoothstep(0.07,0.36,right.x),right.y*smoothstep(0.07,0.36,left.x))
        *(1.-smoothstep(2.4,6.,age));
    let jitter=noise(q*86.);
    let clear=0.024+smoothstep(0.06,1.71,age*(0.48+gain*1.12));
    let trail=(1.-smoothstep(0.,0.39,age))*smoothstep(0.,0.035,age);
    let arc=select(right.z,left.z,left.x<right.x);
    let film=trail*(0.18+0.82*noise(vec2f(arc*900.,0.)));
    var lens=vec3f(0.);
    if rain {
        let big=drop_lens(q+vec2f(0.,g.eye.w*0.012-g.water.z*0.34),30.,1.);
        let fine=drop_lens(q,59.,0.);
        lens=clear*(big+0.53*fine)*water;
    }
    let drops=lens.x*0.86;
    let slush=smoothstep(0.37,0.8,0.48*jitter+0.52*noise(q*23.));
    // Warm centre glass stays considerably clearer than the edges.
    let cold_edge=max(smoothstep(0.42,0.68,abs(q.x)),smoothstep(0.66,1.02,q.y));
    let heat=1.-g.optics.z*(0.76-0.41*cold_edge);
    let frost=((0.024+fresh)*(0.076+0.75*slush)+ridge*0.32)*g.optics.w*(0.52+0.48*cold_edge)*heat;
    let relief=frost*0.19+(0.086*film+ridge*0.14)*density;
    let slope=vec2f(dpdx(relief),dpdy(relief))-select(vec2f(0.),lens.yz,rain);
    let size=vec2f(textureDimensions(backdrop));
    let uv=i.clip.xy/size;
    let d=clamp(slope*0.023,vec2f(-0.0095),vec2f(0.0095))*vec2f(size.y/size.x,1.);
    let inset=0.5/size;
    let refracted=textureSampleLevel(backdrop,film_sampler,clamp(uv+d,inset,1.-inset),0.).rgb;
    let sky=g.ambient.rgb*0.91+g.horizon.rgb*0.32;
    let spark=smoothstep(0.03,0.38,dot(slope,vec2f(-0.68,0.74)));
    let snow=sky*(0.62+jitter*0.48);
    var result=refracted;
    if rain {
        let reflected_sky=sky*(0.14+0.12*jitter);
        result=refracted*(1.-0.41*clamp(drops,0.,1.))+reflected_sky*spark*water;
    }
    result=mix(result,snow,clamp(frost*0.76,0.,0.88));
    result=mix(result,sky,(0.028*film+0.045*ridge)*density);
    return vec4f(result,1.);
}

// Moisture on the *inner* pane. Glass coordinates keep it fixed under
// camera motion. Heated outlets clear two fans from the bottom upwards.
fn condensation(p:vec3f,front:bool)->f32{
    let uv=select(vec2f(p.z,(p.y-0.88)*1.95),vec2f(p.x,(p.z+1.29)*1.05),front);
    let flecks=noise(uv*116.);
    let cloud=noise(uv*vec2f(8.,6.))+0.32*noise(uv*29.)+0.18*flecks-0.75;
    let rim=select(abs(uv.y-0.47)*2.,length((uv-vec2f(-0.09,0.5))*vec2f(1.48,1.85)),front);
    let border=smoothstep(0.45,1.06,rim+0.11*cloud);
    let fan=vec2f((abs(uv.x)-0.30)*1.3,uv.y*0.91);
    let travel=select(uv.y*0.59+0.32,length(fan),front);
    let vent=1.-smoothstep(g.optics.z*1.5-0.24,g.optics.z*1.5+0.13,travel+cloud*0.065);
    let film=g.optics.y*(0.14+0.68*border+0.17*cloud+0.06*flecks);
    return clamp(film*(1.-vent),0.,0.78);
}
