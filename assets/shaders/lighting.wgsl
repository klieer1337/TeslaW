// Atmosphere, skylight and practical lights use the same linear HDR space.
// The forward lobe is also applied to distant objects, so the forest
// approaches the sky colour at the horizon rather than a flat fog colour.
fn haze(d:vec3f)->vec3f{
    let a=max(0.,dot(d,g.sun.xyz));
    let a2=a*a;
    let a4=a2*a2;
    return g.horizon.rgb+g.direct.rgb*(a4*a4*(0.105+0.27*g.ambient.w));
}
// Integrate suspended snow along the visible part of the ray. One shadow
// lookup per lobe and sample keeps the high quality path independent of PCF.
fn shaft_visibility(p:vec3f,lens:u32)->f32{
    let q=g.lamps[lens]*vec4f(p,1.);
    let c=q.xyz/max(0.18,q.w);
    if max(abs(c.x),abs(c.y))>0.985 || c.z<=0. || c.z>=1. {return 1.;}
    let uv=vec2f(0.25+0.5*f32(lens),0.5)+c.xy*vec2f(0.25,-0.5);
    return mix(1.,textureSampleCompareLevel(lamp_depth,shadow_s,uv,c.z-0.00044/q.w),0.86*g.lamp_state.z);
}
// The interval ends on the first visible surface or at the edge of the pool.
fn beam_mist(ray:vec3f,r:f32)->vec3f{
    let density=(max(0.,g.air.x-0.004)+g.climate.x*0.004)*(1.-g.sun.w);
    if density<=0. || g.paint.w<0.5 || dot(ray,g.models[0][1].xyz)>0.21 {return vec3f(0.);}
    let forward=-g.models[0][2].xyz;
    let rate=dot(ray,forward);
    let rel=g.eye.xyz-g.car.xyz;
    let entry=2.23-dot(rel,forward);
    if rate<0.25 || r*rate<=entry {return vec3f(0.);}
    let near=max(0.,entry/rate);
    let span=min(35.+14.*g.optics.x,r-near);
    let rich=g.water.w>0.5 && density>0.006;
    let taps=select(1u,select(4u,6u,g.water.w>1.5),rich);
    var total=0.;
    let right=g.models[0][0].xyz;
    let up=g.models[0][1].xyz;
    // Bound both lamp lobes in car space, including steering and high beam.
    // Outside either envelope the contribution is below a display step.
    let base=vec2f(dot(rel,right)+entry*g.lamp_state.w,dot(rel,up)-0.69);
    let slope=vec2f(dot(ray,right)-rate*g.lamp_state.w,dot(ray,up));
    let step_len=span/f32(taps);
    for (var k=0u;k<taps;k++){
        let t=near+step_len*(f32(k)+0.5);
        let z=t*rate-entry;
        let xy=base+slope*t;
        if any(abs(xy)>vec2f(2.2,1.31)+vec2f(0.82,0.22)*z) {continue;}
        let x=xy.x;
        let y=xy.y;
        let p=rel+ray*t;
        let side=(x+vec2f(0.655,-0.655)+z*vec2f(0.036,-0.060))/(0.59+0.29*z);
        let vertical=(y+0.025*z)/(0.52+0.074*z);
        var powers=g.lamp_state.xy*exp2(-2.2*side*side-2.6*vertical*vertical);
        if g.optics.x>0.001 {
            let axis=(x+vec2f(0.655,-0.655))/(0.31+0.132*z);
            let height=(y-0.01*z)/(0.29+0.058*z);
            powers+=g.optics.x*g.lamp_state.xy*exp2(-1.9*axis*axis-1.6*height*height);
        }
        if rich && g.lamp_state.z>0. && powers.x+powers.y>0.012 {
            powers*=vec2f(shaft_visibility(p,0u),shaft_visibility(p,1u));
        }
        let lobes=powers.x+powers.y;
        let haze=1.+0.16*sin(p.x*0.68+p.z*0.34+g.car.z*0.34-g.eye.w*g.air.y*0.68);
        total+=haze*lobes*exp2(-1.44*g.air.x*(t+z))/(1.+0.0026*z*z);
    }
    return vec3f(0.115,0.154,0.203)*(total*density*span/f32(taps)*smoothstep(0.25,0.7,rate));
}
fn fog(c:vec3f,p:vec3f)->vec3f{
    let delta=p-g.eye.xyz;
    let r=length(delta);
    let density=g.air.x*max(0.,r-5.)*mix(0.55,1.,smoothstep(8.,60.,r));
    let air=exp2(-1.4427*density*exp2(-max(delta.y,0.)*0.038));
    let ray=delta/max(0.01,r);
    return mix(haze(ray),c,air)+beam_mist(ray,r);
}
fn cloud_noise(p:vec2f,footprint:f32)->f32{
    return mix(noise(p),0.5,smoothstep(0.18,0.84,footprint));
}
fn sky_color(d:vec3f)->vec3f{
    let h=max(d.y,0.);
    let a=max(0.,dot(d,g.sun.xyz));
    let sun_dist=length(d-g.sun.xyz);
    let soft=max(fwidth(sun_dist),0.0004);
    let clear=g.horizon.w;
    let dusk=g.ambient.w;
    let height=1.-exp2(-h*mix(5.,12.,clear));
    // A slanted wind layer breaks up the horizontal bands near the horizon.
    let projected=d.xz/(h+0.125);
    let uv=mat2x2f(1.31,0.63,-0.57,1.86)*projected+g.eye.w*vec2f(0.005,0.0015);
    let span=max(length(dpdx(uv)),length(dpdy(uv)));
    let body=cloud_noise(uv,span);
    let swirl=uv*2.06+body*0.91;
    let layer=0.45*body+0.26*cloud_noise(swirl,span*2.15)
        +0.15*cloud_noise(swirl*2.3,span*4.8)+0.09*cloud_noise(uv*9.15,span*9.15)
        +0.05*cloud_noise(uv*17.9,span*17.9);
    let cirrus=cloud_noise(uv*vec2f(3.1,10.6)+layer*2.,span*10.6);
    let thickness=smoothstep(0.515,0.87,layer+g.air.z*0.59+0.156*(cirrus-0.5));
    let rim=4.*thickness*(1.-thickness);
    let glow=pow(a,24.);
    let rose=vec3f(0.66,0.15,0.085)*dusk*(1.-height);
    let underside=g.ambient.rgb*(0.42+layer*0.53+0.20*cirrus)+rose;
    let lining=g.direct.rgb*(0.043+0.14*glow+0.18*rim)*(0.55+0.60*cirrus);
    let clouds=underside+lining;
    var vault=mix(g.zenith.rgb+rose*0.38,clouds,thickness);
    if g.sun.w<0.7 && clear>0.32 {
        // Equal-area projection keeps star density bounded at the horizon.
        let star=d.xz*206./sqrt(1.+h);
        let seed=hash(floor(star));
        let px=max(length(dpdx(star)),length(dpdy(star)));
        let radius=min(0.49,0.23+0.74*px);
        let dot_star=(1.-smoothstep(0.,radius,length(fract(star)-0.5)))
            *(0.053/(radius*radius))*(1.-smoothstep(0.28,0.52,px));
        vault+=vec3f(0.31,0.39,0.49)*smoothstep(0.988,1.,seed)*dot_star
            *clear*(1.-thickness)*(1.-smoothstep(0.,0.7,g.sun.w));
    }
    let disk=1.-smoothstep(0.011-soft,0.011+soft,sun_dist);
    let halo=0.16*glow+0.93/(1.+1200.*sun_dist*sun_dist);
    let through=(1.-0.94*thickness)*clear;
    let moon=vec3f(0.29,0.40,0.58)*clear*(1.-smoothstep(0.,0.19,g.sun.w))*smoothstep(0.025,0.12,g.sun.y);
    let emitter=moon+vec3f(1.0,0.79,0.48)*14.*g.direct.w*smoothstep(0.10,0.27,g.sun.w);
    return mix(haze(d),vault,height)+through*(halo*g.direct.rgb+disk*emitter)+beam_mist(d,100.);
}

fn environment(r:vec3f,rough:f32)->vec3f{
    let h=smoothstep(-0.06,0.49,r.y);
    let sky=mix(g.horizon.rgb,g.zenith.rgb,smoothstep(0.,1.,r.y));
    let forest=g.ambient.rgb*vec3f(0.107,0.167,0.195);
    var c=mix(forest,sky*1.52,h);
    if g.prefs.y>0.5 && rough<0.69 && r.y<0.54 && r.y> -0.22 {
        let u=atan2(r.x,r.z)*3.1;
        let v=1.-(r.y+0.12)*1.54;
        let crown=textureSampleLevel(spruce,linear_s,vec2f(fract(u),clamp(v,0.,1.)),2.5+rough*4.);
        let weight=(1.-smoothstep(0.21,0.69,rough))*(1.-smoothstep(0.44,0.54,r.y));
        c=mix(c,crown.rgb*g.ambient.rgb*0.52,crown.a*weight);
    }
    return mix(g.ambient.rgb*(0.26+0.34*g.air.w),c,smoothstep(-0.34,-0.05,r.y));
}

// Reproject the sampled lobe towards the ground beneath the reflection or
// a distant forest shell. Account for the actual capture origin of each face.
fn probe_light(p:vec3f,r:vec3f,rough:f32)->vec3f{
    let a=abs(r);
    // Blend origins across edges when the car has moved between faces.
    let a4=(a*a)*(a*a);
    let weights=a4*a4;
    let offsets=select(vec3u(0,2,4),vec3u(1,3,5),r<vec3f(0.));
    let origin=(weights.x*g.probe_origins[offsets.x].xyz+
                weights.y*g.probe_origins[offsets.y].xyz+
                weights.z*g.probe_origins[offsets.z].xyz)/dot(weights,vec3f(1.));
    let depth=mix(23.,135.,smoothstep(0.18,0.69,r.y));
    let road=min(depth,max(0.15,p.y)/max(0.001,-r.y));
    let ray=normalize(p+r*mix(depth,road,smoothstep(0.04,0.29,-r.y))-origin);
    let radius=0.0015+rough*rough*0.26;
    let du=normalize(cross(ray,select(vec3f(0.,1.,0.),vec3f(1.,0.,0.),abs(ray.y)>0.88)))*radius;
    let dv=cross(ray,du);
    let c=textureSampleLevel(local_sky,linear_s,ray+du,0.).rgb+
          textureSampleLevel(local_sky,linear_s,ray-du,0.).rgb+
          textureSampleLevel(local_sky,linear_s,ray+dv,0.).rgb+
          textureSampleLevel(local_sky,linear_s,ray-dv,0.).rgb;
    let reflected=c*0.25;
    let highlight=max(reflected.r,max(reflected.g,reflected.b));
    return reflected*(0.89/(1.+0.19*highlight));
}

// The depth atlas is split left/right. Guard each half against sampler
// bleed. Bias in light space scales inversely with the distance to the lamp.
fn lamp_visibility(relative:vec3f,lens:u32)->f32{
    let q=g.lamps[lens]*vec4f(relative,1.);
    let p=q.xyz/max(0.18,q.w);
    let extent=max(abs(p.x),abs(p.y));
    if extent>=0.992 || p.z<=0. || p.z>=1. {return 1.;}
    let uv=vec2f(0.25+0.5*f32(lens),0.5)+p.xy*vec2f(0.25,-0.5);
    let z=p.z-0.00036/q.w;
    // One bilinear comparison per lens near the bumper. At distance
    // use a wider horizontal footprint for the widening penumbra.
    var visibility=textureSampleCompareLevel(lamp_depth,shadow_s,uv,z);
    if q.w>12. && textureDimensions(lamp_depth).x>1024u {
        let w=vec2f(0.00121,0.00062)*smoothstep(12.,29.,q.w);
        visibility=0.34*visibility+0.33*(textureSampleCompareLevel(lamp_depth,shadow_s,uv+w,z)
            +textureSampleCompareLevel(lamp_depth,shadow_s,uv-w,z));
    }
    let fade=(1.-smoothstep(0.88,0.992,extent))*(1.-smoothstep(42.+57.*g.optics.x,93.+69.*g.optics.x,q.w));
    return mix(1.,visibility,g.lamp_state.z*fade*0.92);
}

// Horizontal and vertical profiles of each dipped beam. The central lobes
// overlap, so a failed lamp still leaves a narrow view across the centre.
fn headlight(p:vec3f)->vec3f{
    if g.paint.w<0.5 {return vec3f(0.);}
    let d=p-g.car.xyz;
    let z=-dot(d,g.models[0][2].xyz)-2.23;
    if z<0.08 || z>112.+51.*min(1.,g.optics.x*80.) {return vec3f(0.);}
    let x=dot(d,g.models[0][0].xyz)-g.lamp_state.w*z;
    let y=dot(d,g.models[0][1].xyz)-0.69;
    let cutoff=0.25+z*mix(-0.013,0.006,smoothstep(-0.6,2.1,x));
    let edge=0.075+0.010*z;
    if abs(x)>2.7+z*0.79 || y>cutoff+0.185*z+0.68 {return vec3f(0.);}
    let high=1.-smoothstep(cutoff-edge,cutoff+edge,y);
    let vertical=(y+0.046*z)/(0.52+0.118*z);
    let left=x+0.655+0.036*z;
    let right=x-0.655-0.060*z;
    let lateral=vec2f(left,right)/(1.11+0.254*z);
    let hot=exp2(-2.2*lateral*lateral);
    let wide=(x-0.04*z)/(1.42+0.50*z);
    let shoulder=exp2(-3.45*wide*wide);
    var powers=g.lamp_state.xy*(0.36*hot+0.18*shoulder);
    let vertical_weight=exp2(-1.85*vertical*vertical)*(0.06+0.94*high);
    powers*=vertical_weight*(1.-smoothstep(78.,112.,z))/(1.+0.00121*z*z);
    if g.optics.x>0.001 {
        // A separate, near-horizontal pair of projectors above the low cutoff.
        let axis=(x+vec2f(0.655,-0.655))/(0.51+0.112*z);
        let rise=(y-0.006*z)/(0.31+0.056*z);
        let focus=exp2(-1.65*axis*axis-1.84*rise*rise);
        let reach=smoothstep(1.6,14.,z)*(1.-smoothstep(112.,163.,z));
        powers+=g.lamp_state.xy*focus*(0.72*g.optics.x*reach/(1.+0.00027*z*z));
    }
    // Avoid PCF above the cut-off and beyond the lit shoulder, where
    // the contrast falls below one output level even on fresh snow.
    if g.lamp_state.z>0. && z<93.+69.*g.optics.x && powers.x+powers.y>0.0004 {
        if powers.x>0. {powers.x*=lamp_visibility(d,0u);}
        if powers.y>0. {powers.y*=lamp_visibility(d,1u);}
    }
    let intensity=powers.x+powers.y;
    let near=smoothstep(0.1,2.85,z);
    let mist=exp2(-0.82*g.air.x*z);
    let pool=g.zenith.w*intensity*near*mist;
    return vec3f(0.81,0.925,1.)*pool;
}

// Driver and traffic use the same brake and position-light switch for
// the housing, its halo and the reflection on wet or icy ground.
fn tail_power(id:u32,brake:f32)->f32{
    let running=select(1.,g.paint.w,id==0u);
    return running*(0.34+0.88*(1.-g.sun.w))+4.5*brake;
}

// Diffuse spill on snow and dry tarmac is separate from the wet specular.
fn rear_spill(coord:vec2f,id:u32,brake:f32)->vec3f{
    let z=coord.y-2.21;
    let reverse=id==0u && g.motion.x< -0.2;
    if z< -0.42 || z>select(5.,14.,reverse) {return vec3f(0.);}
    let power=lamp(select(g.ends[id].z,g.ends[id].w,coord.x>0.));
    let dx=abs(coord.x)-0.66;
    let film=(1.-0.91*g.sun.w)*power*smoothstep(-0.42,0.26,z);
    let pool=exp2(-7.2*dx*dx/(1.+0.35*z*z)-1.9*abs(z-0.18));
    var c=vec3f(0.055,0.0009,0.0004)*(tail_power(id,brake)*pool);
    if reverse {
        let width=dx/(0.81+0.32*abs(z));
        c+=vec3f(0.13,0.165,0.20)*exp2(-1.6*width*width-0.047*z*z)*smoothstep(-0.25,0.62,z);
    }
    return film*c;
}

fn indicator_pool(p:vec2f,id:u32)->vec3f{
    if abs(p.y)>5.8 || abs(p.x)>3. || g.signals[id].x+g.signals[id].y==0. {return vec3f(0.);}
    let side=select(0u,1u,p.x>0.);
    let power=g.signals[id][side]*lamp(g.ends[id][side+select(0u,2u,p.y>0.)]);
    let v=(abs(p)-vec2f(0.85,2.38))*vec2f(2.31,1.53);
    return vec3f(0.036,0.009,0.0007)*power*exp2(-dot(v,v))*smoothstep(1.96,2.52,abs(p.y))*(1.-0.86*g.sun.w);
}

fn cabin_fill(p:vec3f,n:vec3f)->vec3f{
    let dash=vec3f(0.,0.85,-0.62);
    let d=dash-p;
    let r2=dot(d,d);
    let lamp=max(0.,dot(n,d)*inverseSqrt(0.001+r2));
    // The center display is a local bounce source. Keep its radius tight so
    // the headliner does not wash out when the rest of the cabin is dark.
    let screen=(0.24+0.76*lamp)*smoothstep(-0.7,-0.41,p.z)/(1.+7.8*r2);
    let foot=(vec3f(abs(p.x),p.y,p.z)-vec3f(0.42,0.48,-0.83))*vec3f(3.8,4.1,2.4);
    let well=exp(-dot(foot,foot))*(1.-smoothstep(0.55,0.69,p.y));
    let pool=vec3f(0.073,0.060,0.045)*well;
    var light=vec3f(0.072,0.118,0.176)*screen+vec3f(0.006,0.011,0.019)+pool;
    if g.sun.w>0.99 {return light;}
    for(var k=0u;k<4u;k++){
        let source=g.cabin_sources[k];
        if source.w<=0.001 {continue;}
        let delta=source.xyz-p;
        let dir=delta*inverseSqrt(dot(delta,delta)+0.01);
        let warm=k<2u;
        let rgb=select(vec3f(0.38,0.55,0.78),vec3f(0.61,0.30,0.115),warm);
        // Trace the ray to a side window or the windscreen. The belt line,
        // pillars and roof break up the moving pool of light.
        let wall=(0.79-sign(dir.x)*p.x)/max(abs(dir.x),0.01);
        let front=(select(1.03,1.26,dir.z>0.)-sign(dir.z)*p.z)/max(abs(dir.z),0.01);
        let aperture=p+dir*max(0.,min(wall,front));
        let belt=smoothstep(0.48,1.01,aperture.y)*(1.-smoothstep(1.28,1.61,aperture.y));
        let pillar=mix(0.26,1.,smoothstep(0.01,0.18,abs(aperture.z-0.22)));
        let grazing=0.15+0.85*max(0.,dot(n,dir));
        // Rear seats and the head rests screen the front footwells from
        // following traffic. Weight incident energy by the window aperture.
        let occlusion=select(1.,0.17+0.38*smoothstep(0.85,1.19,p.y),!warm && dir.z>0.);
        let strength=source.w*min(1.35,145./(12.+dot(delta,delta)))*occlusion;
        let trim=0.36+0.64*smoothstep(0.41,0.93,p.y);
        light+=rgb*strength*grazing*(0.034+0.966*belt*pillar)*trim*select(0.22,0.126,warm);
    }
    return light;
}

// Lamp scattering is derived from the resolved emissive pixels in
// post.wgsl. There is no independent emitter in front of the bumper.

// Project a pair of finite lights through the eye onto the local road plane.
// The wide vertical lobe stretches over the wet aggregate at grazing angles.
fn streaks(coord:vec2f,eye:vec2f,eye_h:f32,film:f32,tilt:vec2f,id:u32,brake:f32)->vec3f{
    let front=eye.y<0.;
    let distance=abs(eye.y)-2.22;
    let z=coord.y*sign(eye.y)-2.22;
    if distance<0.6 || z<0. || z>distance || z>41. {return vec3f(0.);}
    let t=z/distance;
    let axis=coord.x-eye.x*t;
    let offset=axis+tilt.x*(0.61+z*0.063);
    let dx=(abs(offset)-0.69*(1.-t))/(0.14+0.037*z);
    let height=select(0.85,0.68,front);
    let peak=height/max(0.96,height+eye_h);
    let dy=(t-peak+tilt.y*0.14)/(0.20+0.04*film);
    let width=exp2(-1.6*dx*dx-1.42*dy*dy);
    let intact=g.ends[id][select(2u,0u,front)+select(0u,1u,offset>0.)];
    let strength=film*lamp(intact)*width*smoothstep(0.,0.46,z)*(1.-smoothstep(25.,41.,z));
    var tail=vec3f(0.24,0.003,0.001)*tail_power(id,brake);
    if id==0u && g.motion.x< -0.2 {tail+=vec3f(0.26,0.34,0.4);}
    let pulse=g.signals[id][select(0u,1u,offset>0.)];
    let running=select(1.,g.paint.w,id==0u);
    let light=select(tail,vec3f(0.94,1.23,1.57)*running,front)+vec3f(1.12,0.26,0.014)*pulse;
    return light*strength/(1.+0.006*z*z+0.32*eye.x*eye.x/(distance*distance));
}
