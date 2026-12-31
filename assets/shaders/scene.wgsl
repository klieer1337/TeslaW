struct Globals {
    vp:mat4x4f, sky_rays:mat4x4f, near_sun:mat4x4f, far_sun:mat4x4f,
    eye:vec4f, sun:vec4f, air:vec4f, climate:vec4f, paint:vec4f,
    car:vec4f, ahead:vec4f, prefs:vec4f,
    models:array<mat4x4f,22>,
    motion:vec4f, wheels:array<vec4f,4>,traffic:array<vec4f,5>,
    instruments:vec4f,
    ends:array<vec4f,6>, sides:array<vec4f,6>,
    impact:vec4f, impulse:vec4f, drift:vec4f, scrape:vec4f,
    direct:vec4f, ambient:vec4f, horizon:vec4f, zenith:vec4f,
    lamps:array<mat4x4f,2>,lamp_state:vec4f,
    relative_vp:mat4x4f,
    chimneys:array<vec4f,12>,
    probe_origins:array<vec4f,6>,
    water:vec4f,
    wipe:vec4f, exposure:vec4f, arcs:array<vec4f,2>, cut:vec4f, curve:array<vec4f,12>, rest:array<vec4f,25>,
    optics:vec4f, signals:array<vec4f,6>, cabin_sources:array<vec4f,4>,
    equipment:vec4f, winter:vec4f,
    accumulation:vec4f, flanks:vec4f, road_spray:vec4f, reverse_spray:vec4f,
    fittings:vec4f, panels:array<vec4f,2>,
    rims:array<vec4f,4>, hubs:array<vec4f,4>,
    glass_origin:array<vec4f,6>, glass_repeat:array<vec4f,6>,
}
@group(0) @binding(0) var<uniform> g:Globals;
@group(0) @binding(1) var spruce:texture_2d<f32>;
@group(0) @binding(2) var linear_s:sampler;
@group(0) @binding(3) var bough_tex:texture_2d<f32>;
@group(0) @binding(4) var surfaces:texture_2d_array<f32>;
@group(0) @binding(5) var tiled:sampler;
@group(0) @binding(6) var onboard:texture_2d<f32>;
@group(0) @binding(7) var rear_image:texture_2d<f32>;
@group(0) @binding(8) var local_sky:texture_cube<f32>;
@group(1) @binding(0) var shadow0:texture_depth_2d;
@group(1) @binding(1) var shadow1:texture_depth_2d;
@group(1) @binding(2) var shadow_s:sampler_comparison;
@group(1) @binding(3) var lamp_depth:texture_depth_2d;

struct Vertex {
    @location(0) p:vec3f,@location(1) n:vec3f,@location(2) rgb:vec3f,
    @location(3) props:vec4f,@location(4) uv:vec2f,
    @location(5) instance:u32,
}
struct Vary {
    @builtin(position) clip:vec4f,
    @location(0) p:vec3f,@location(1) n:vec3f,@location(2) rgb:vec3f,
    @location(3) @interpolate(flat) props:vec4f,@location(4) uv:vec2f,
    @location(5) object:vec3f,
}
// Three consecutive sagging spans. Centres of the grips and points on
// the rope use the same height, even in the sun shadow maps.
fn rope_height(x:f32)->f32{
    let t=min(1.,abs(x)/32.);
    let side=max(0.,abs(x)-32.);
    let k=fract(side/64.);
    return 0.105*clamp(x,-32.,32.)+2.8*t*t
        +side*select(0.16,0.35,x>0.)-8.*k*(1.-k);
}
fn scene(v:Vertex)->Vary{
    if v.props.z==23. { return blade(v); }
    var p=v.p;var n=v.n;
    var object=v.p;
    var uv=v.uv;
    if(v.props.z==9.){
        uv.x=v.props.w-1.;
        object-=g.wheels[u32(uv.x)].xyz;
    }
    var props=v.props;var rgb=v.rgb;
    if(v.props.z<10.){
        var bone=u32(v.props.w);
        var detached=false;
        props.w=f32(v.instance);
        if(v.instance>0u){
            if(bone>0u&&bone<5u){
                let a=-g.traffic[v.instance-1u].x;
                let spin=mat2x2f(cos(a),sin(a),-sin(a),cos(a));
                let pivot=g.wheels[bone-1u].yz;
                p=vec3f(p.x,spin*(p.yz-pivot)+pivot);
                n=vec3f(n.x,spin*n.yz);
            }
            bone=9u+v.instance;
            if(v.props.z==1.){rgb=select(vec3f(0.055,0.073,0.09),vec3f(0.65,0.69,0.72),v.instance%2u==0u);}
        }else{
            if bone==9u && v.props.z==8. {uv.y=9.;}
            if(v.props.z==1.){rgb=g.paint.xyz;}
            if v.props.z==0. && bone>=1u && bone<=4u && g.equipment.x>0.5 {
                let metal=array<vec3f,3>(vec3f(0.048,0.058,0.072),vec3f(0.445,0.215,0.073),vec3f(0.72,0.76,0.81));
                rgb=metal[min(u32(g.equipment.x)-1u,2u)];
                props.x=select(0.32,0.16,g.equipment.x>2.5);
                props.y=0.93;
            }
            if bone>=1u && bone<=4u && g.rims[bone-1u].z>0. {
                // Plastic deformation in the rotating wheel's own space.
                let id=bone-1u;
                let local=p-g.wheels[id].xyz;
                let d=g.rims[id];
                let r=max(0.0001,length(local.yz));
                let dir=local.yz/r;
                let zone=smoothstep(0.73,0.996,dot(dir,d.xy));
                let lip=smoothstep(0.093,0.266,r);
                let bead=1.-smoothstep(0.282,0.357,r);
                let fold=zone*lip*d.z;
                let face=smoothstep(-0.09,0.08,local.x*sign(p.x));
                let crush=fold*(0.014+0.026*face)*bead;
                p-=vec3f(sign(p.x)*crush,dir*fold*(0.007+0.023*bead));
                let tangent=vec2f(-dir.y,dir.x);
                n=normalize(n+vec3f(0.,tangent*dot(tangent,d.xy)*fold*bead*1.86));
                if v.props.z==0. {
                    let scuff=fold*face*smoothstep(0.237,0.274,r);
                    rgb=mix(rgb,vec3f(0.65,0.63,0.57),scuff);
                    props.x+=0.41*scuff;
                }
            }
            if v.props.z==8. && v.uv.x>=0. && bone==0u && g.equipment.w>0.5 {
                let leather=array<vec3f,3>(vec3f(0.86,0.794,0.69),vec3f(0.46,0.154,0.054),vec3f(0.066,0.077,0.095));
                // Keep the grab handles, console, window sill and door pockets
                // graphite. Upholstery follows the seats and the door inserts.
                let side=smoothstep(0.655,0.737,abs(p.x));
                let seats=smoothstep(0.25,0.405,p.y)*(1.-smoothstep(1.11,1.26,p.y))
                    *smoothstep(-0.445,-0.18,p.z)*max(smoothstep(0.115,0.18,abs(p.x)),smoothstep(0.48,0.64,p.z));
                let insert=smoothstep(0.405,0.50,p.y)*(1.-smoothstep(0.728,0.805,p.y));
                let weight=mix(seats,insert*0.76,side);
                rgb=mix(rgb,leather[min(u32(g.equipment.w)-1u,2u)],weight*0.94);
                props.x=mix(props.x,select(0.58,0.94,g.equipment.w>2.5),weight);
                props.y*=1.-weight;
            }
            if v.uv.x< -6.5 {
                let rear=v.uv.x< -7.5;
                if select(g.fittings.x,g.fittings.y,rear)<0.5 {p=vec3f(0.);}
            }
            if bone>=20u && select(g.fittings.x,g.fittings.y,bone==21u)>0.5 {
                // Once free, the rigid shell uses its own contact profile.
                // Further deformation of the car must not move this mesh.
                detached=true;
                // A separated fascia has no connection to the lighting circuit.
                if v.props.z==4. || v.props.z==5. {props.z=0.;rgb=vec3f(0.065,0.052,0.04);}
            }
        }
        // Open the missing scuttle on the player car. Move the entire
        // folded lip, including the underside, as one piece.
        if v.instance==0u && v.props.z==1. && p.y>0.88 && abs(p.x)<0.71 {
            let gap=p.z-edge_z(p.x);
            if gap>0. && gap<0.064 {
                let tuck=1.-smoothstep(0.65,0.71,abs(p.x));
                p.z-=tuck*(0.046+0.056*p.x*p.x);
                p.y-=tuck*0.005;
                object=p;
            }
        }
        if(!detached && (v.props.w==0. || v.props.w>=20.) && v.props.z!=7. && v.uv.x> -6.5 && damaged(v.instance)){
            let body=crumple(p,n,v.instance);
            p=body[0]; n=body[1];
        }
        let model=g.models[bone];
        p=(model*vec4f(p,1.)).xyz;
        n=(model*vec4f(n,0.)).xyz;
        if v.instance==0u && v.props.z==9. && g.rims[bone-1u].z>0. {
            // The tread turns. Its contact patch remains at road level.
            let floor=g.hubs[bone-1u].w;
            let flat=g.rims[bone-1u].w;
            let height=p.y-floor;
            let squat=1.-smoothstep(-0.024,0.080,height);
            let wall=smoothstep(0.065,0.113,abs(object.x));
            p+=model[0].xyz*sign(object.x)*wall*0.036*squat*flat;
            p.y=floor+max(0.,height)*smoothstep(-0.012,0.022,height);
            n=normalize(mix(n,vec3f(0.,-1.,0.),(1.-wall)*squat*0.72));
        }
    }else{
        p-=g.car.xyz;
        if v.props.z==10. && g.winter.y>0. {
            p.y+=v.props.w*g.winter.y;
            n=normalize(n+vec3f(-v.props.x,0.,v.props.y)*g.winter.y);
        }
        if v.props.z==21. {
            p.y+=rope_height(v.uv.x);
        }else if (v.props.z==19. || v.props.z==20.) && v.props.w!=0. {
            let sign_x=sign(v.props.w);
            let phase=(abs(v.props.w)-1.)*76.+select(34.,-18.5,sign_x>0.);
            let x=(fract((phase+g.eye.w*sign_x*4.85)/456.+0.5)-0.5)*456.;
            p+=vec3f(x,rope_height(x),0.);
        }
    }
    return Vary(g.relative_vp*vec4f(p,1.),p,n,rgb,props,uv,object);
}
@vertex fn vs(v:Vertex)->Vary{return scene(v);}
@vertex fn depth0(v:Vertex)->@builtin(position) vec4f{return g.near_sun*vec4f(scene(v).p+g.car.xyz,1.);}
@vertex fn depth1(v:Vertex)->@builtin(position) vec4f{return g.far_sun*vec4f(scene(v).p+g.car.xyz,1.);}
@vertex fn depth_left(v:Vertex)->@builtin(position) vec4f{
    return g.lamps[0]*vec4f(scene(v).p,1.);
}
@vertex fn depth_right(v:Vertex)->@builtin(position) vec4f{
    return g.lamps[1]*vec4f(scene(v).p,1.);
}

const QUAD=array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(1,1),vec2f(0,0),vec2f(1,1),vec2f(0,1));
struct Instance{@location(0) root:vec4f,@location(1) variation:vec4f,@builtin(vertex_index) idx:u32}
fn fir(i:Instance,m:mat4x4f,view:vec3f)->Vary{
    // Two bands share the same UV projection. The top tapers with the
    // measured silhouette of both spruce variants, skipping empty texels.
    let corner=QUAD[i.idx%6u];
    let y=(corner.y+f32(i.idx/6u))*0.5;
    let q=vec2f(mix(corner.x,0.5,max(y-0.5,0.)*1.6),y);
    let h=i.root.w;
    let r=i.variation;
    let tangent=normalize(vec3f(view.z,0.,-view.x));
    let p=i.root.xyz+vec3f(0.,q.y*h,0.)+tangent*(q.x-0.5)*(0.31+0.18*r.y)*h;
    let u=select(q.x,1.-q.x,abs(r.w)>0.5);
    let uv=vec2f((u*0.994+0.003+step(0.43,r.x))*0.5,1.-q.y);
    let lift=(q.y-0.032)*h-0.1;
    let side_light=1.+(q.x-0.5)*dot(tangent,g.sun.xyz)*(1.-g.air.z)*0.84;
    // Billboard height needs perspective interpolation. props is flat per triangle.
    let fade=mesh_weight(i.root,r);
    let position=select(m*vec4f(p,1.),vec4f(0.,0.,-1.,1.),fade>=1.);
    return Vary(position,p,vec3f(lift,0.,0.),vec3f((0.58+0.5*r.z)*(0.45+0.55*q.y)*side_light),vec4f(fade,0.,0.,0.),uv,vec3f(0.));
}
@vertex fn tree(i:Instance)->Vary{return fir(i,g.vp,g.eye.xyz-i.root.xyz);}
@vertex fn tree0(i:Instance)->Vary{return fir(i,g.near_sun,g.sun.xyz);}
@vertex fn tree1(i:Instance)->Vary{return fir(i,g.far_sun,g.sun.xyz);}
@fragment fn cutout(i:Vary){if(textureSample(spruce,linear_s,i.uv).a<0.42||tree_dither(i.clip.xy)<i.props.x){discard;}}

fn hash(p:vec2f)->f32{
    var t=fract(vec3f(p.xyx)*vec3f(0.1031,0.1030,0.0973));
    t+=dot(t,t.yzx+33.33);
    return fract((t.x+t.y)*t.z);
}
fn noise(p:vec2f)->f32{
    let f=fract(p);let a=f*f*(3.-2.*f);let b=floor(p);
    return mix(mix(hash(b),hash(b+vec2f(1,0)),a.x),mix(hash(b+vec2f(0,1)),hash(b+vec2f(1)),a.x),a.y);
}
struct Screen{@builtin(position) clip:vec4f,@location(0) uv:vec2f}
@vertex fn fullscreen(@builtin(vertex_index) id:u32)->Screen{
    let xy=vec2f(f32((id<<1u)&2u),f32(id&2u))*2.-1.;
    return Screen(vec4f(xy,0.,1.),xy);
}
@fragment fn sky(i:Screen)->@location(0) vec4f{
    let ray=normalize((g.sky_rays*vec4f(i.uv,1.,0.)).xyz);
    return vec4f(sky_color(ray),1.);
}
fn shadow(p:vec3f)->f32{
    if(g.prefs.x<0.5 || g.sun.w==0.){return 1.;}
    let strength=smoothstep(0.,0.078,g.direct.w);
    let a=(g.near_sun*vec4f(p,1.)).xyz;
    let b=(g.far_sun*vec4f(p,1.)).xyz;
    let flip=vec2f(0.5,-0.5);
    let near_edge=max(abs(a.x),abs(a.y));
    let far_edge=max(abs(b.x),abs(b.y));
    if(far_edge>=0.99){return 1.;}
    var near=1.;
    if(near_edge<0.98){
        let uv=a.xy*flip+0.5;
        let z=a.z-0.00022;
        if g.prefs.x>1.5 {
            // Four bilinear comparisons in a rotated square.
            let step_uv=1./vec2f(textureDimensions(shadow0));
            let x=step_uv*vec2f(0.78,0.31);
            let y=step_uv*vec2f(-0.31,0.78);
            near=0.25*(textureSampleCompareLevel(shadow0,shadow_s,uv+x,z)
                +textureSampleCompareLevel(shadow0,shadow_s,uv-x,z)
                +textureSampleCompareLevel(shadow0,shadow_s,uv+y,z)
                +textureSampleCompareLevel(shadow0,shadow_s,uv-y,z));
        }else{near=textureSampleCompareLevel(shadow0,shadow_s,uv,z);}
        if(near_edge<=0.85){return mix(1.,near,strength);}
    }
    let far=textureSampleCompareLevel(shadow1,shadow_s,b.xy*flip+0.5,b.z-0.00063);
    let blended=mix(near,far,smoothstep(0.85,0.98,near_edge));
    return mix(1.,blended,strength*(1.-smoothstep(0.86,0.99,far_edge)));
}
@fragment fn branches(i:Vary)->@location(0) vec4f{
    let t=textureSampleBias(spruce,linear_s,i.uv,g.prefs.z);
    if(t.a<0.42||tree_dither(i.clip.xy)<i.props.x||obscures_inspection(i.p)){discard;}
    // A soft snow collar where bark intersects the bank, measured in metres.
    let dust=1.-smoothstep(-0.08,0.22,i.n.x);
    let bark=mix(t.rgb*i.rgb,vec3f(0.28,0.31,0.34),dust);
    let c=bark*(g.ambient.rgb*1.12+g.direct.rgb*(0.29*shadow(i.p))+headlight(i.p));
    return vec4f(fog(c,i.p),1.);
}
fn pbr(n:vec3f,v:vec3f,base:vec3f,metal:f32,rough:f32,p:vec3f,local:vec4f)->vec3f{
    let l=g.sun.xyz;let half_vec=normalize(l+v);
    let nv=max(dot(n,v),0.001);let nl=max(dot(n,l),0.);
    let nh=max(dot(n,half_vec),0.);
    let f0=mix(vec3f(0.04),base,metal);
    let f=f0+(1.-f0)*pow(1.-clamp(dot(v,half_vec),0.,1.),5.);
    let k=(rough+1.)*(rough+1.)/8.;
    let vis=0.25/((nv*(1.-k)+k)*(nl*(1.-k)+k));
    let a=rough*rough*rough*rough;
    let q=nh*nh*(a-1.)+1.;
    let spec=f*vis*a/max(0.00001,3.14159*q*q);
    let direct=nl*g.direct.rgb*shadow(p+n*0.012)*((1.-metal)*(1.-f)*base/3.14159+min(spec,vec3f(9.)));
    let ambient=g.ambient.rgb*(0.62+0.38*n.y);
    let fres=f0+(max(vec3f(1.-rough),f0)-f0)*pow(1.-nv,5.);
    let env=mix(environment(reflect(-v,n),rough),local.rgb,local.a);
    let beam=headlight(p)/(1.+base.g*1.86);
    let facing=clamp(dot(n,-g.ahead.xyz),0.,1.);
    let paint_light=beam*(1.-0.38*metal)*(0.9+0.46*facing);
    return direct+base*(ambient*(1.-metal*0.73)+paint_light)+env*fres*(1.-0.74*rough);
}
// Match the existing 41 degree rear camera, cropped and mirrored.
// The two guides approximate a bicycle path on level pavement.
fn backup_image(q:vec2f)->vec3f{
    let uv=vec2f(0.5-(q.x-0.5)*0.63,q.y);
    let live=rear_tap(uv,vec2f(0.),vec2f(768.,288.));
    let sy=(1.-2.*uv.y)*0.373885;
    let t=1.24/max(0.02,0.077-sy);
    let z=t*(1.+0.077*sy);
    let size=vec2f(768.,288.);
    let x=(0.5-uv.x)*2.0*0.373885*(size.x/size.y)*t;
    let wheelbase=max(0.5,abs(g.wheels[0].z-g.wheels[2].z));
    let curvature=tan(g.motion.w)/wheelbase;
    let gap=z+1.96-0.5*wheelbase;
    let turn=curvature*gap;
    let center=turn*gap/(1.+sqrt(max(0.,1.-turn*turn)));
    let side=abs(x-center);
    let border=abs(side-0.96);
    let bar=max(abs(z-4.)-0.043,abs(side-0.74)-0.25);
    let rail=min(border-0.047,bar);
    let aa=clamp(fwidth(rail),0.015,0.12);
    let mask=(1.-smoothstep(-aa,aa,rail))*(1.-smoothstep(6.7,7.2,z))
        *(1.-smoothstep(0.77,0.96,abs(curvature*gap)));
    let tint=select(vec3f(0.18,0.97,0.63),vec3f(1.,0.44,0.025),z<4.);
    return mix(live*(1.38-0.55*g.sun.w),tint,0.9*mask);
}
// The centre screen has its own canvas. Filter small glyphs in the
// projected pixel footprint and bring the UI palette into scene radiance.
fn dashboard(uv:vec2f)->vec3f{
    if g.instruments.w<0.5 {return vec3f(0.004,0.008,0.012);}
    let rear_uv=(uv*vec2f(1440.,720.)-vec2f(520.,84.))/vec2f(920.,541.);
    if g.instruments.w>1.5 && all(rear_uv>=vec2f(0.)) && all(rear_uv<=vec2f(1.)) {return backup_image(rear_uv);}
    let a=dpdx(uv)*0.25;
    let b=dpdy(uv)*0.25;
    let rgb=0.25*(
        textureSampleLevel(onboard,linear_s,uv+a+b,0.).rgb+
        textureSampleLevel(onboard,linear_s,uv-a+b,0.).rgb+
        textureSampleLevel(onboard,linear_s,uv+a-b,0.).rgb+
        textureSampleLevel(onboard,linear_s,uv-a-b,0.).rgb);
    let response=rgb*(0.12+rgb*0.49)/max(vec3f(0.28),1.25-rgb*0.80);
    let sheen=(1.-uv.y)*vec3f(0.006,0.009,0.013);
    return response*(0.54+0.57*g.sun.w)+sheen*(0.24+g.sun.w);
}
// The source GLB has no usable UVs on several parts. Project in bind
// space, so grain stays attached through suspension, steering and spin.
fn material_tex(p:vec3f,layer:i32)->vec4f{
    let normal=cross(dpdx(p),dpdy(p));
    var w=normal*normal;
    w/=max(1e-20,w.x+w.y+w.z);
    return textureSample(surfaces,tiled,p.yz,layer)*w.x
        +textureSample(surfaces,tiled,p.xz,layer)*w.y
        +textureSample(surfaces,tiled,p.xy,layer)*w.z;
}
fn bump(n:vec3f,p:vec3f,h:f32)->vec3f{
    let u=dpdx(p);let v=dpdy(p);
    let r=cross(v,n);let s=cross(n,u);
    let det=dot(u,r);
    let grad=dpdx(h)*r+dpdy(h)*s;
    return normalize(n-sign(det)*grad/max(abs(det),1e-10));
}
// Water is anchored to the body. Gravity and airflow move larger drops.
fn beads(coord:vec2f,scale:f32,pull:f32)->f32{
    let grid=coord*scale;
    let cell=floor(grid);
    let seed=hash(cell);
    let r=0.069+0.153*seed*seed;
    let moving=pull*smoothstep(0.68,0.82,seed);
    let center=vec2f(0.5)+vec2f(hash(cell+4.8)-0.5,hash(cell+8.1)-0.5)*0.43;
    let delta=fract(grid)-center;
    let d=vec2f(delta.x,delta.y*(1.-0.36*moving));
    let mound=max(0.,1.-dot(d,d)/(r*r));
    let tail=(1.-smoothstep(0.015,0.06,abs(delta.x)))*smoothstep(0.,0.24,delta.y)
        *(1.-smoothstep(0.24,0.48,delta.y));
    return (mound+0.32*moving*tail)*(1.-smoothstep(0.16,0.58,length(fwidth(grid))))*smoothstep(0.18,0.5,seed);
}
fn rain_skin(p:vec3f,n:vec3f)->f32{
    let local=abs(vec3f(dot(n,g.models[0][0].xyz),dot(n,g.models[0][1].xyz),dot(n,g.models[0][2].xyz)));
    let horiz=local.y>max(local.x,local.z);
    let plane=select(select(p.xy,p.zy,local.x>local.z),p.xz,horiz);
    let side=local.x>local.z && !horiz;
    let slide=plane-vec2f(select(0.,g.water.x,side),select(g.water.y,g.water.z,horiz));
    let fine=select(0.,0.73*beads(plane,56.,0.),g.water.w>1.);
    return (fine+0.84*beads(slide,34.,1.))*smoothstep(0.025,0.8,g.climate.x);
}
// Shared by glass and painted surfaces. Seed tiny flecks immediately,
// then grow patches around them as the physical snow load increases.
fn settled_snow(p:vec3f, mass:f32, grains:f32)->f32{
    let drift_noise=noise(p.xz*7.7+vec2f(2.1,-4.2));
    let spun=mat2x2f(0.82,0.572,-0.572,0.82)*p.xz;
    let fine=0.63*noise(spun*49.7)+0.37*noise(p.xz*113.+drift_noise);
    let clumps=clamp(0.39*drift_noise+0.28*fine+0.33*grains,0.,1.);
    let load=clamp(mass,0.,1.);
    let flecks=smoothstep(0.49,0.89,0.65*fine+0.35*grains);
    let cover=smoothstep(0.66,1.02,clumps+0.84*load);
    return clamp((0.07+0.43*flecks)*(1.-exp2(-8.*load))+
        cover*smoothstep(0.,0.22,load),0.,1.);
}
// Body-local snow. A spray fan climbs behind each tyre, settles along
// the rocker, and leaves a compact ridge on the rolled wheel arch.
fn thrown_snow(p:vec3f,axle:u32,side:u32,grain:f32,swirl:f32)->f32{
    let id=side+axle;
    let q=p.yz-g.wheels[id].yz;
    let range_z=abs(q.y);
    let load=select(g.reverse_spray[id],g.road_spray[id],q.y>0.);
    let packed=max(g.road_spray[id],g.reverse_spray[id]);
    let lip=1.-smoothstep(0.39,0.55,length(q)+0.085*(grain-0.5)+0.051*(swirl-0.5));
    let after=smoothstep(0.23,0.52,range_z)*(1.-smoothstep(0.57,2.95,range_z));
    let height=p.y+(swirl-0.5)*0.26+(grain-0.5)*0.22;
    let reach=0.46+0.29*min(1.,range_z*0.88);
    let sill=1.-smoothstep(0.20,0.43,height);
    let streak=1.-smoothstep(0.16,reach,height);
    return max(0.97*packed*lip,load*after*max(0.87*sill,streak));
}

// x = fresh crystals, y = road spray. Project detail onto the facing
// panel so the noise does not stretch into vertical bands on doors.
fn body_snow(p:vec3f,n:vec3f,grain:f32)->vec2f{
    let right=select(0u,1u,p.x>0.);
    let side=smoothstep(0.54,0.84,abs(p.x));
    let end=smoothstep(1.69,2.21,abs(p.z));
    let hood=1.-smoothstep(-1.32,-0.59,p.z);
    let top=mix(mix(g.winter.x,g.accumulation.y,smoothstep(0.79,1.94,p.z)),g.accumulation.x,hood);
    let up=dot(n,g.models[0][1].xyz);
    let cover=smoothstep(0.15,0.87,up+(grain-0.5)*0.36)*smoothstep(0.13,0.63,p.y);
    let upper=cover*settled_snow(p,top,grain);
    let plane=vec2f(p.z+sign(p.z)*(0.94-abs(p.x))*end,p.y);
    let field=noise(plane*vec2f(5.1,13.4)+4.79*sign(p.x));
    let swirl=noise(plane*vec2f(17.,62.)+vec2f(p.y*23.,-abs(p.z)*9.));
    let spray=max(thrown_snow(p,0u,right,grain,field),thrown_snow(p,2u,right,grain,field));
    let wake=select(g.reverse_spray[right],g.road_spray[2u+right],p.z>0.);
    let rear=end*wake*0.68*(1.-smoothstep(0.23,0.86,p.y+0.26*(field-0.5)));
    let band=max(side*spray,rear);
    let speck=grain*0.48+swirl*0.32+field*0.20;
    let grime=smoothstep(0.,0.29,band)*smoothstep(0.50,0.92,speck+band*0.57);
    let windward=g.flanks[right]*side*(0.39+field*0.75+0.19*swirl);
    let frontal=select(g.accumulation.z,g.accumulation.w,p.z>0.)*end;
    let drift=max(windward,frontal);
    let ridge=1.-smoothstep(0.,0.105,abs(p.y-(0.89+0.05*p.z)));
    let air=settled_snow(vec3f(plane.x,0.,plane.y),drift,grain)
        *(0.28+0.37*field+0.23*ridge)*max(side,end);
    return vec2f(max(upper,air),grime*(1.-upper));
}

@fragment fn surface(i:Vary)->@location(0) vec4f{
    // Interpolate position before adding the world origin. Screen-space
    // derivatives must be measured here, especially on leather and paint.
    let p=i.p+g.car.xyz;let kind=i.props.z;let v=normalize((g.eye.xyz-g.car.xyz)-i.p);
    var n=normalize(i.n);if(dot(v,n)<0.){n=-n;}
    var base=i.rgb;var rough=i.props.x;var metal=i.props.y;
    var glow=vec3f(0.);var alpha=1.;var ao=1.;
    if(kind==10.){
        let d=abs(i.uv.x);
        let road=road_material(i.uv,fwidth(i.uv),g.air.w,g.climate.z);
        base=road.albedo;
        rough=road.roughness;
        n=normalize(n+vec3f(road.slope.x,0.,-road.slope.y));
        metal=0.;
        let rel=i.p;
        let local=vec2f(dot(rel,vec3f(-g.ahead.z,0.,g.ahead.x)),dot(rel,g.ahead.xyz));
        let under=max(abs(local.x)/1.12,abs(local.y)/2.49);
        let contact=length((abs(local)-vec2f(0.79,1.445))/vec2f(0.35,0.39));
        ao=(0.065+0.935*smoothstep(0.52,1.26,under))*(0.1+0.9*smoothstep(0.1,1.1,contact));
        // Local contact occlusion remains visible after dusk or with
        // sun shadows disabled. Project the shell along its actual axis.
        if any(g.fittings.xy>vec2f(0.5)) {
            for(var k=0u;k<2u;k++){
                if g.fittings[k]<0.5 {continue;}
                let model=g.models[20u+k];
                let delta=rel-g.panels[k].xyz;
                if dot(delta,delta)>2.25 {continue;}
                let axis=model[0].xyz;
                let along=clamp(dot(delta,axis),-0.77,0.77);
                let separation=delta-along*axis;
                let footprint=dot(separation.xz,separation.xz);
                let falloff=1.-smoothstep(0.18,0.68,abs(separation.y));
                ao*=1.-0.74*falloff*exp2(-footprint*13.8);
            }
        }
        ao*=0.66+0.34*smoothstep(0.,0.85,abs(d-10.8));
        ao*=i.rgb.x*(1.-0.25*smoothstep(10.8,16.,d));
        // The extra green channel on the snow is baked lamplight falloff.
        glow+=vec3f(1.,0.43,0.13)*max(i.rgb.g-i.rgb.r,0.)*(0.043+0.53*(1.-g.sun.w));
        // Restrict the local sky capture to smooth water/ice. Distance
        // fade keeps the parallax approximation near the capture position.
        if g.prefs.y>0.5 && road.film>0.41 && g.probe_origins[0].w>0.5 && dot(rel,rel)<1156. {
            let wetness=smoothstep(0.41,0.96,road.film);
            let reflection=probe_light(rel,reflect(-v,n),rough);
            let fresnel=pow(1.-clamp(dot(n,v),0.,1.),3.);
            let weight=wetness*(0.08+fresnel*0.61)*(1.-smoothstep(15.,34.,length(rel)));
            glow+=min(reflection,vec3f(2.4))*weight;
            base*=1.-weight*0.52;
        }
        let wet=road.film*(1.-0.81*g.sun.w)*g.prefs.y;
        if(g.prefs.w<0.5&&d<8.5){
            for(var k=0u;k<5u;k++){
                if g.traffic[k].w<0.5 {continue;}
                let car_mat=g.models[10u+k];
                let delta=rel-car_mat[3].xyz;
                if abs(delta.z)>45. || abs(delta.x)>24. {continue;}
                let coord=vec2f(dot(delta,car_mat[0].xyz),dot(delta,car_mat[2].xyz));
                let r=max(abs(coord.x)/1.14,abs(coord.y)/2.54);
                ao*=0.12+0.88*smoothstep(0.54,1.31,r);
                glow+=rear_spill(coord,k+1u,g.traffic[k].y)+indicator_pool(coord,k+1u);
                if coord.y< -2. && coord.y> -38. && g.sun.w<1. {
                    let lateral=coord.x/(1.18-coord.y*0.36);
                    let fall=smoothstep(2.,5.,-coord.y)*(1.-smoothstep(17.,38.,-coord.y))*(1.-smoothstep(7.5,8.5,d));
                    let beams=mix(lamp(g.ends[k+1u].x),lamp(g.ends[k+1u].y),smoothstep(-1.,1.,coord.x));
                    glow+=vec3f(0.108,0.15,0.19)*exp2(-4.3*lateral*lateral)/(1.+0.011*coord.y*coord.y)*(1.-g.sun.w)*fall*beams;
                }
                if wet>0. {
                    let view=(g.eye.xyz-g.car.xyz)-car_mat[3].xyz;
                    let eye=vec2f(dot(view,car_mat[0].xyz),dot(view,car_mat[2].xyz));
                    glow+=streaks(coord,eye,dot(view,car_mat[1].xyz),wet,road.slope,k+1u,g.traffic[k].y);
                }
            }
        }
        glow+=indicator_pool(vec2f(local.x,-local.y),0u);
        let flash=g.signals[0].x+g.signals[0].y>0.;
        if g.climate.w>0.5 || g.ahead.w>0. || g.motion.x< -0.2 || flash {
            glow+=rear_spill(vec2f(local.x,-local.y),0u,g.ahead.w);
            if wet>0. {
                let view=g.eye.xyz-g.car.xyz;
                let eye=vec2f(dot(view,vec3f(-g.ahead.z,0.,g.ahead.x)),-dot(view,g.ahead.xyz));
                if eye.y>0. || g.paint.w>0.5 || flash {
                    glow+=streaks(vec2f(local.x,-local.y),eye,dot(view,g.models[0][1].xyz),wet,road.slope,0u,g.ahead.w);
                }
            }
        }
    }
    if(kind==11.||kind==12.){if(g.prefs.w>0.5 && distance(p,g.eye.xyz)<4.0){discard;}}
    if((kind>10. || (kind<10. && i.props.w>0.)) && obscures_inspection(p)){discard;}
    if(kind==11.){
        if i.props.w==2. {
            let stone=material_tex(i.object*0.54,0);
            let cap=smoothstep(0.14,0.52,base.r);
            base*=1.+(stone.b-0.44)*mix(1.4,0.29,cap);
            n=bump(n,i.p,stone.b*mix(0.009,0.001,cap));
        }
        if i.props.y==0.55 {
            let salt=textureSample(surfaces,tiled,vec2f(p.z,p.y)*vec2f(0.71,2.6),0);
            base*=0.85+0.29*salt.b;
            rough+=0.19*(salt.a-0.5);
            // Fasteners along the recessed strip of the steel guardrail.
            let stud=length(vec2f((i.uv.y-0.5)*0.028,(i.uv.x-0.028)*3.));
            if i.props.w==1. {
                let edge=max(0.001,fwidth(stud)*0.58);
                base*=1.+0.95*(1.-smoothstep(0.012-edge,0.012+edge,stud));
            }
        }
    }
    if kind==14. || kind==18. {
        let grain=material_tex(i.object*vec3f(0.52,1.8,0.52),2);
        let timber=kind==14.;
        let course=p.y*select(3.21,5.1,timber);
        let row=floor(course);
        let run=dot(p.xz,vec2f(n.z,-n.x))*1.42+0.5*row;
        let edge=abs(fract(course)-0.5);
        let mortar=select(max(edge,abs(fract(run)-0.5)),edge,timber);
        let weight=1.-smoothstep(0.21,0.75,fwidth(course));
        let groove=smoothstep(0.41,0.49,mortar)*weight;
        let variation=select(hash(vec2f(row,floor(run))),hash(vec2f(row,0.)),timber);
        base*= (0.56+0.84*grain.b)*(1.+weight*0.34*(variation-0.5))
            *mix(1.,select(0.51,0.23,timber),groove);
        metal=0.; rough=0.85;
        n=bump(n,i.p,grain.b*0.022 - 0.008*groove);
        ao=0.84;
    }
    if kind==15. {
        // Glazing, timber muntins, a translucent curtain and a dark jamb.
        let q=abs(i.uv-0.5);
        let w=clamp(fwidth(i.uv),vec2f(0.002),vec2f(0.14));
        let dist=vec2f(q.x,min(abs(i.uv.y-0.36),abs(i.uv.y-0.69)));
        let bar=smoothstep(vec2f(0.016)-0.52*w,vec2f(0.016)+0.52*w,dist);
        let pane=bar.x*bar.y*(1.-smoothstep(0.44,0.5,max(q.x,q.y)));
        let folds=0.51+0.18*cos(i.uv.x*49.);
        let curtain=mix(1.,folds,smoothstep(0.26,0.37,q.x));
        let dusk=1.-smoothstep(0.28,1.,g.sun.w);
        let occupied=smoothstep(0.14,0.29,base.r);
        let inside=(0.53+0.61*i.uv.y)*curtain;
        glow=base*occupied*inside*(0.6+3.4*dusk)*pane;
        glow+=environment(reflect(-v,n),0.17)*0.43*pane;
        base=vec3f(0.034,0.019,0.011);
        metal=0.07; rough=0.37;
    }
    if kind==16. {
        let crust=material_tex(i.object*0.43,1);
        metal=0.;rough=0.94;
        base*=0.89+0.23*crust.b;
        n=bump(n,i.p,0.012*crust.b);
    }
    if kind==17. {
        glow=base*(0.72+11.*(1.-g.sun.w));
        rough=0.39;
    }
    if kind==22. {
        let q=(i.uv-0.5)*2.;
        if dot(q,q)>1. {discard;}
        glow=base*(0.39+14.*(1.-g.sun.w));
        metal=0.; rough=0.25;
    }
    if kind==19. || kind==21. {
        metal=select(0.42,0.13,base.r>0.59);
        rough=select(0.62,0.26,base.r>0.59 && base.g<0.25);
    }
    if kind==20. {
        let q=abs(i.uv-0.5);
        let edge=clamp(fwidth(i.uv.x)*0.43,0.005,0.12);
        let bar=min(min(0.5-q.x,q.x),0.5-q.y);
        let pane=smoothstep(0.032-edge,0.032+edge,bar);
        glow=(environment(reflect(-v,n),0.18)*0.51+vec3f(0.95,0.36,0.084)*(1.-g.sun.w))*pane;
        base*=0.26+0.74*pane;
        metal=0.1; rough=0.22;
    }
    if kind>=14. {
        // Eliminate the distant edge of the streaming window on clear days.
        let opacity=1.-smoothstep(153.,224.,distance(g.eye.xyz,p));
        glow*=opacity;
        let lit=fog(pbr(n,v,base,metal,rough,p,vec4f(0.))*ao+glow,p);
        return vec4f(mix(haze(-v)+beam_mist(-v,100.),lit,opacity),1.);
    }
    if(kind==13.){
        let q=i.uv-0.5;
        let border=max(q.y-0.376,0.866*abs(q.x)-0.5*(q.y+0.41));
        let aa=clamp(fwidth(border)*0.5,0.0007,0.035);
        let ring=smoothstep(-0.078-aa,-0.078+aa,border)*(1.-smoothstep(-0.01-aa,-0.01+aa,border));
        let stem=max(abs(q.x)-(0.034-0.04*q.y),abs(q.y+0.01)-0.128);
        let mark=min(stem,length(q-vec2f(0.,0.204))-0.04);
        base=mix(vec3f(0.86),vec3f(0.82,0.009,0.004),ring);
        base=mix(vec3f(0.005),base,smoothstep(-aa,aa,mark));
        glow=base*headlight(p)*2.1;
    }
    // Lacquered enamel and polished, bevelled metal. Moving reflections
    // use the cabin windows in car space, independent of the fob's swing.
    if kind==0. && i.uv.x< -0.5 && i.uv.x> -1.5 {
        let ray=reflect(-v,n);
        let q=vec3f(dot(ray,g.models[0][0].xyz),dot(ray,g.models[0][1].xyz),dot(ray,g.models[0][2].xyz));
        let offset=q.y+q.x*0.34;
        let edge=pow(1.-clamp(dot(n,v),0.,1.),4.);
        let window=smoothstep(-0.49,-0.27,offset)*(1.-smoothstep(0.42,0.54,offset));
        let stripe=exp2(-310.*(offset+0.38)*(offset+0.38));
        let light=0.16+0.84*g.sun.w;
        let sky=environment(ray,rough);
        if i.uv.y>1.5 && i.uv.y<2.5 {
            let shine=(0.008+0.018*window+0.018*stripe)*light;
            return vec4f(vec3f(0.008,0.008,0.009)+shine+sky*(0.012+edge*0.3),1.);
        }
        // Front facets catch the window. Narrow side walls reflect
        // the dark cabin, preserving the silhouette against snow.
        let face=abs(dot(n,normalize(g.models[17][2].xyz*0.738-g.models[17][0].xyz*0.674)));
        let facet=smoothstep(0.76,1.,face);
        let chrome=(0.055+0.47*window+stripe)*(0.06+0.94*facet);
        let silver=select(chrome,0.89+0.18*window,i.uv.y>2.5);
        let reflection=sky*(0.012+0.14*facet)+vec3f(0.94,0.973,1.)*light*silver;
        return vec4f(reflection,1.);
    }
    if kind==0. && i.uv.x< -4.5 && i.uv.x> -5.5 {
        glow+=vec3f(0.32,0.51,0.62)*(0.14+0.28*g.paint.w);
    }
    if(kind==8.){
        let steering=i.uv.y>8.5;
        // Interior materials share the source mesh's kind, but they do not
        // share the same response at night. Light gray trim needs a controlled
        // blue lift, while the black suede and leather should stay matte and
        // close to black. Without this profile, the environment term makes
        // the whole cabin read as one white reflective texture.
        let night=1.-smoothstep(0.03,0.68,g.sun.w);
        let light_trim=smoothstep(0.12,0.27,base.r);
        let headliner=smoothstep(1.02,1.22,i.object.y);
        let night_albedo=mix(0.88,0.62,light_trim)*mix(1.,0.78,headliner);
        base*=mix(1.,night_albedo,night);
        rough=max(rough,mix(0.58,0.82,night));
        metal*=0.06;
        if i.props.w==0. {
            let local_n=vec3f(dot(n,g.models[0][0].xyz),dot(n,g.models[0][1].xyz),dot(n,g.models[0][2].xyz));
            let cabin_zone=mix(1.,0.76,headliner);
            // Sample light at the rotated wheel, but keep the leather grain
            // in the original coordinates so it stays attached to the rim.
            let pos=vec3f(dot(i.p,g.models[0][0].xyz),dot(i.p,g.models[0][1].xyz),dot(i.p,g.models[0][2].xyz));
            glow+=cabin_fill(pos,local_n)*(1.-g.sun.w)*0.30*cabin_zone;
            if g.winter.z>0.001 {
                let delta=vec3f(0.,1.302,0.034)-pos;
                let distance2=dot(delta,delta);
                let diffuse=max(0.,dot(local_n,delta)*inverseSqrt(distance2+0.0001));
                let mask=(0.16+0.84*diffuse)*smoothstep(0.13,0.88,pos.y);
                let lit=(0.012+base*0.34)*mask/(0.56+2.7*distance2);
                glow+=vec3f(1.,0.66,0.36)*lit*g.winter.z*0.82;
                if i.uv.x< -5.5 {glow+=vec3f(2.6,1.96,1.23)*g.winter.z;}
            }
            // A slim, indirect light under the dashboard and along the doors.
            if !steering && i.uv.x>=0. && g.paint.w>0. && g.sun.w<0.7 && i.object.y>0.62 && i.object.y<0.94 {
                let depth=abs(i.object.z+0.743);
                let side=smoothstep(0.70,0.79,abs(i.object.x));
                let gate=max(side,1.-smoothstep(0.05,0.22,depth));
                let strip=abs(i.object.y-0.795+0.022*max(0.,i.object.z+0.26));
                glow+=vec3f(0.024,0.073,0.127)*exp2(-strip*65.)*gate*(1.-g.sun.w);
            }
            // Cool bounce from the footwell. The moving pads cast soft
            // shadows onto the mat under the steering column.
            if i.object.y<0.58 && i.object.z< -0.64 && i.object.x<0. {
                let well=(i.object-vec3f(-0.355,0.39,-0.97))*vec3f(4.7,5.7,5.1);
                let floor=exp2(-dot(well,well));
                let gas=(g.models[15]*vec4f(-0.285,0.376,-0.992,1.)).xyz;
                let brake=(g.models[16]*vec4f(-0.371,0.375,-0.991,1.)).xyz;
                let a=(gas-i.p)-g.models[0][1].xyz*0.055-g.models[0][2].xyz*0.046;
                let b=(brake-i.p)-g.models[0][1].xyz*0.055-g.models[0][2].xyz*0.046;
                let contact=max(exp2(-dot(a,a)*520.),exp2(-dot(b,b)*355.));
                glow+=vec3f(0.018,0.023,0.031)*floor*(0.25+g.sun.w);
                glow*=1.-0.81*contact;
            }
        }
        let grain=material_tex(i.object*select(4.8,7.2,steering),3);
        // The soft headliner and visors scatter light over a broader
        // lobe than the leather. Keep their short fibres sub-millimetre.
        let cloth=smoothstep(1.04,1.22,i.object.y);
        n=bump(n,i.p,grain.b*mix(select(0.00062,0.00024,steering),0.000064,cloth));
        rough=mix(clamp(rough+(grain.a-0.5)*0.38,0.4,0.94),0.92,cloth);
        metal*=1.-cloth;
        base*=mix(0.64+grain.b*0.84,0.83+grain.b*0.43,cloth);
        ao*=0.53+0.47*smoothstep(0.31,1.10,i.object.y);
    }
    if kind==0. && i.uv.x< -1.5 && i.uv.x> -2.5 {
        let grain=material_tex(i.object*vec3f(2.4,31.,3.),3);
        rough=max(rough,0.53)+0.13*grain.b;
        base*=0.80+0.31*grain.b;
        glow+=base*vec3f(0.16,0.146,0.115)*(1.-g.sun.w*0.68);
    }
    if(kind==9.){
        let rubber=material_tex(i.object*3.1,3);
        let radius=length(i.object.yz);
        let rim=1.-smoothstep(0.001,0.0035,min(abs(radius-0.285),abs(radius-0.322)));
        let split=abs(fract(i.object.x*25.+0.5)-0.5);
        let angle=atan2(i.object.y,i.object.z);
        let grooves=smoothstep(0.34,0.356,radius)*max(1.-smoothstep(0.035,0.12,split),
            smoothstep(0.78,0.96,cos(angle*62.+abs(i.object.x)*74.)));
        let compound=select(0.,g.equipment.z,i.props.w==0.);
        let shoulder=smoothstep(0.31,0.352,radius);
        let siping=1.-smoothstep(0.055,0.139,abs(fract(angle*19.+abs(i.object.x)*21.)-0.5));
        let winter_pattern=select(grooves,max(0.65*grooves,siping*shoulder),compound>0.5);
        let cut=winter_pattern*(1.-smoothstep(0.002,0.023,length(fwidth(i.object))));
        base*=0.63+rubber.b+0.39*rim-0.57*cut;
        rough=0.76+0.34*(rubber.a-0.5)-rim*0.18;
        n=bump(n,i.p,0.0009*rubber.b+0.0006*rim-0.0026*cut);
        if i.props.w==0. {
            let id=u32(clamp(round(i.uv.x),0.,3.));
            let packed=max(g.road_spray[id],g.reverse_spray[id]);
            let speck=packed*smoothstep(0.40,0.77,rubber.b+0.23*cut)*shoulder;
            base=mix(base,vec3f(0.54,0.59,0.64),speck*0.81);
        }
        if compound>0.5 {
            let line=1.-smoothstep(0.001,0.003,abs(radius-0.305));
            let ink=select(vec3f(0.24,0.3,0.35),vec3f(0.41,0.38,0.29),compound>1.5);
            base=mix(base,ink,line*0.68);
            if compound>1.5{
                let pin=vec2f(fract(angle*9.39)-0.5,(abs(i.object.x)-0.084)*22.);
                let stud=(1.-smoothstep(0.038,0.122,length(pin)))*shoulder;
                base=mix(base,vec3f(0.57,0.59,0.61),stud);
                metal=mix(metal,0.93,stud);
            }
        }
    }
    let car_id=u32(clamp(i.props.w,0.,5.));
    let use_probe=car_id==0u && g.probe_origins[0].w>0.5;
    var local=vec4f(0.);
    // Model component IDs are constant on every triangle, including
    // the front quarter by the mirrors and the top corners at the seal.
    let pane=round(i.uv.y);
    let front_glass=pane==1.;
    let exterior=car_id==0u && g.instruments.w<0.5 && kind>=1. && kind<=3.;
    var wet_coat=0.;
    var drops=0.;
    if exterior && !(kind==2. && front_glass) && g.climate.z>0. && g.climate.x>0. {
        wet_coat=smoothstep(0.,0.74,g.climate.x);
        if g.water.w>0. {
            drops=rain_skin(i.object,n)*(1.-smoothstep(8.,14.,distance(p,g.eye.xyz)));
            n=bump(n,i.p,0.00094*drops);
        }
    }
    if(kind==1.){
        let spray_map=material_tex(i.object*vec3f(1.7,2.4,1.3),1);
        let scatter=material_tex(i.object*3.5,0);
        let arch=abs(abs(i.object.z)-abs(g.wheels[0].z));
        let skirt=1.-smoothstep(0.16,0.64,i.object.y-0.27*(spray_map.a-0.5)-0.18*(1.-smoothstep(0.25,0.75,arch)));
        let index=select(0u,1u,i.object.x>0.);
        let road_dust=max(max(g.road_spray[index],g.road_spray[index+2u]),
                          max(g.reverse_spray[index],g.reverse_spray[index+2u]));
        let dust=select(g.air.w,road_dust,car_id==0u);
        let salt=skirt*smoothstep(0.24,0.73,0.52*spray_map.b+0.49*scatter.b)*(0.11+0.74*dust);
        base=mix(base,vec3f(0.31,0.305,0.29),salt);
        metal=0.49-0.34*salt;
        rough=0.205+salt*0.54+0.022*(scatter.a-0.5)-0.069*wet_coat;
        base*=1.-0.086*wet_coat;
        n=bump(n,i.p,0.0006*salt+0.000025*scatter.b);
        let rim=pow(1.-clamp(dot(n,v),0.,1.),5.);
        let coat=0.045+rim*0.29+0.047*wet_coat+0.26*drops;
        let reflected=reflect(-v,n);
        if use_probe {
            local=vec4f(probe_light(i.p,reflected,0.12+salt*0.41),0.83*(1.-salt));
        }
        let clearcoat=select(environment(reflected,0.075),local.rgb,use_probe);
        glow+=clearcoat*coat*(1.-salt);
        ao*=0.42+0.58*smoothstep(0.18,0.92,i.object.y);
        if car_id==0u && (g.winter.x>0.0001 || dust>0.0001 || any(g.accumulation>vec4f(0.0001)) || g.flanks[index]>0.0001) {
            let layer=body_snow(i.object,n,0.6*spray_map.b+0.4*scatter.b);
            let fresh=vec3f(0.78,0.84,0.91)*(0.86+0.29*spray_map.b);
            let slush=mix(vec3f(0.36,0.38,0.41),fresh,smoothstep(0.23,0.73,scatter.b));
            let powder=clamp(layer.x+layer.y,0.,1.);
            base=mix(mix(base,slush,layer.y),fresh,layer.x);
            rough=mix(rough,0.93,powder);metal*=1.-powder;glow*=1.-powder;
            local.a*=1.-powder;
            n=bump(n,i.p,0.00085*powder);
        }
        if(damaged(car_id)){
            let wear=abrasion(i.object,car_id);
            base=mix(base,vec3f(0.026,0.029,0.038),wear.x);
            base=mix(base,vec3f(0.55,0.53,0.49),wear.y);
            rough=mix(rough,0.72,max(wear.x,wear.y));
            metal=mix(metal,0.86,wear.y);
            glow*=1.-0.86*wear.x;
        }
    }
    if(kind==2.||kind==3.){
        let fres=pow(1.-max(0.,dot(v,n)),3.);
        alpha=select(0.19,0.48,kind==3.)+fres*0.41;
        if exterior {alpha+=0.068+0.31*drops;}
        base=vec3f(0.025,0.044,0.064);metal=0.58;
        let reflected=reflect(-v,n);
        if use_probe {local=vec4f(probe_light(i.p,reflected,0.06),0.94);}
        glow=select(environment(reflected,0.07),local.rgb,use_probe)
            *(0.22+fres*0.68+select(0.,0.098,exterior)+0.66*drops);
        let exposed_side=g.flanks[select(0u,1u,i.object.x>0.)];
        if car_id==0u && pane>=4. && max(g.winter.x,exposed_side)>0.001 {
            // Trace the lower seal where meltwater collects on side glass.
            let uv=i.object.zy;
            let pits=material_tex(i.object*vec3f(2.6,3.8,2.6),1);
            let lower=0.956+0.067*uv.x+0.024*uv.x*uv.x;
            let pillar=0.954+0.55*(uv.x+0.82)-uv.y;
            let upper=1.347-0.24*(uv.x-0.39)*(uv.x-0.39)-uv.y;
            let inset=0.042*(pits.b-0.4)+0.016*noise(uv*16.);
            let sill=1.-smoothstep(0.01,0.136,uv.y-lower-inset);
            let edge=1.-smoothstep(0.,0.047,min(upper,pillar)-inset);
            let deposit=0.46*g.winter.x+0.54*exposed_side;
            let skirt=max(sill,0.58*edge)*smoothstep(0.,0.52,deposit)*smoothstep(0.2,0.70,pits.b);
            let drift=settled_snow(vec3f(uv.x,0.,uv.y),exposed_side,pits.b);
            let frost=max(skirt,drift*0.23);
            alpha=mix(alpha,0.87,frost);
            glow+=g.ambient.rgb*vec3f(0.67,0.8,0.97)*frost;
        }
        if car_id==0u && pane>=2. {
            let roof=pane==2.;
            let rear=pane==3.;
            let tint=g.equipment.y/3.*select(0.37,0.82,exterior);
            alpha=mix(alpha,0.97,tint);
            glow*=1.-0.77*tint;
            base*=1.-0.74*tint;
            if (roof || rear) && max(g.winter.x,g.accumulation.y)>0.001 {
                let skyward=abs(dot(n,g.models[0][1].xyz));
                let grain=material_tex(i.object*2.7,1).b;
                let top=smoothstep(1.235,1.335,i.object.y);
                let mass=mix(g.accumulation.y*0.69,g.winter.x,top);
                let layer=smoothstep(0.39,0.86,skyward)*settled_snow(i.object,mass,grain);
                alpha=mix(alpha,0.98,layer);
                glow*=1.-layer;metal*=1.-layer;
                local.a*=1.-layer;rough=mix(rough,0.93,layer);
                base=mix(base,vec3f(0.78,0.84,0.91)*(0.86+0.29*grain),layer);
            }
        }
        if pane>=1. && car_id==0u && g.optics.y>0.005 {
            let wet=condensation(i.object,front_glass);
            let frost_light=g.ambient.rgb*vec3f(1.37,1.5,1.63)+vec3f(0.05,0.068,0.087);
            glow=mix(glow,frost_light,wet);
            alpha=mix(alpha,0.94,wet);
            rough=mix(rough,0.84,wet);
        }
        if kind==2. && front_glass {
            if car_id==0u && g.water.w<0.5 && g.optics.w>0.001 {
                // No refraction target on the lowest effects setting.
                let q=vec2f(i.object.x,(i.object.z+1.25)*1.08);
                let flux=min(since_blade(q,0u).w,since_blade(q,1u).w);
                let frost=(1.-exp2(-flux*1.18))*g.optics.w*(1.-0.64*g.optics.z)
                    *smoothstep(0.37,0.83,0.48*noise(q*86.)+0.52*noise(q*23.));
                glow+=g.ambient.rgb*0.68*frost;
                alpha=mix(alpha,0.89,frost);
            }
            // Staggered ceramic frit at the top seal, in glass coordinates.
            let inset= -i.object.z-0.279+0.31*i.object.x*i.object.x;
            let grid=vec2f(i.object.x,inset)*176.;
            let phase=vec2f(grid.x+0.5*(floor(grid.y)%2.),grid.y);
            let extent=length(fwidth(grid));
            let radius=0.48*(1.-smoothstep(0.,0.032,inset));
            let dot_ink=1.-smoothstep(radius-0.09,radius+0.09,length(fract(phase)-0.5));
            let ink=mix(dot_ink,3.14159*radius*radius,smoothstep(0.68,1.3,extent))
                *(1.-smoothstep(0.025,0.034,inset));
            let seal=1.-smoothstep(0.043,0.052,i.object.z-edge_z(i.object.x));
            let frit=max(ink,seal);
            alpha=mix(alpha,1.,frit);
            glow*=1.-0.89*frit;
            base=mix(base,vec3f(0.004,0.005,0.006),frit);
        }
        if pane>=1. && damaged(car_id) {
            let cracks=fracture(i.object,car_id,pane);
            if cracks<0. {discard;}
            alpha=mix(alpha,0.94,cracks);
            glow+=vec3f(0.52,0.68,0.79)*cracks*(0.28+0.72*g.sun.w);
        }
    }
    // A small fraction of projector light scatters inside the cover.
    // The recessed bulb itself can be occluded at a three-quarter angle.
    if kind==2. && i.object.z< -1.65 && i.object.y>0.59 && i.object.y<0.855
        && abs(i.object.x)>0.42 && (car_id>0u || g.paint.w>0.5) {
        let ax=abs(i.object.x);
        let lens=lamp(select(g.ends[car_id].x,g.ends[car_id].y,i.object.x>0.));
        let offset=vec2f((ax-0.652)*10.5,(i.object.y-0.674-0.17*(ax-0.652))*34.);
        let hot=exp2(-dot(offset,offset));
        let drl=exp2(-pow(abs((i.object.y-0.724-0.28*(ax-0.652))*92.),2.));
        glow+=vec3f(0.78,0.895,1.)*lens*(0.14+hot*2.6+drl*1.6);
    }
    if((kind==4.||kind==5.||kind==2.||kind==3.) && abs(i.object.z)>1.77 && i.object.y<0.98){
        let broken=1.-lamp(panel_load(i.object,car_id).x);
        if(broken>0.){
            let chips=noise(i.object.xy*93.);
            base=mix(base,vec3f(0.009,0.016,0.024)+0.085*chips,broken);
            rough=mix(rough,0.79,broken);
            alpha=mix(alpha,0.84,broken);
            glow*=1.-0.87*broken;
        }
    }
    if kind==4. {
        if i.object.z<0. && (g.paint.w>0.5 || car_id>0u) {
            // Projector, eyebrow and lower running light have different
            // optics. Only the lamp mesh emits, including on the traffic LOD.
            let ax=abs(i.object.x);
            let strip=smoothstep(0.695,0.735,i.object.y);
            let bumper=1.-smoothstep(0.45,0.56,i.object.y);
            let forward=normalize(-g.models[select(0u,car_id+9u,car_id>0u)][2].xyz);
            let view_gain=smoothstep(0.18,0.94,dot(forward,v));
            let focus=vec2f((ax-0.667)*21.,(i.object.y-0.676)*42.);
            let projector=exp2(-dot(focus,focus));
            let led=0.93+0.07*cos(ax*580.);
            // At distance the bright projector covers a fraction of a
            // pixel. Compensate before HDR downsampling, within the lens
            // silhouette and only when looking down the beam.
            let range=distance(g.eye.xyz-g.car.xyz,i.p);
            let coverage=1.+2.35*smoothstep(10.,31.,range)*view_gain;
            let low=1.48+view_gain*(1.15+8.8*projector)*coverage;
            let running=mix(1.46,0.81,bumper)*led;
            let high=select(0.,g.optics.x,car_id==0u);
            let source=mix(low*(1.+high*view_gain*1.1),running,max(strip,bumper));
            glow=vec3f(0.78,0.91,1.)*source*lamp(select(g.ends[car_id].x,g.ends[car_id].y,i.object.x>0.));
        }else if i.object.z>0. {
            let panel=vec2f(abs(i.object.x)-0.514,i.object.y-0.884);
            let power=lamp(select(g.ends[car_id].z,g.ends[car_id].w,i.object.x>0.));
            var brake=g.ahead.w;
            if car_id>0u {brake=g.traffic[car_id-1u].y;}
            // Separate the outer stop array and the inboard reversing
            // band. They can operate simultaneously on the same lens.
            let led=1.-smoothstep(0.016,0.028,abs(panel.y-0.013-panel.x*0.082));
            let stop=led*smoothstep(0.052,0.082,panel.x);
            glow=vec3f(8.7,0.079,0.019)*power*brake*stop;
            if car_id==0u && g.motion.x< -0.2 {
                let white=1.-smoothstep(0.012,0.021,abs(panel.y));
                let reverse=white*(1.-smoothstep(0.072,0.084,abs(panel.x)));
                glow+=vec3f(2.8,3.55,4.1)*reverse*power;
            }
        }
    }
    if kind==5. {
        var brake=g.ahead.w;
        if car_id>0u {brake=g.traffic[car_id-1u].y;}
        let power=tail_power(car_id,brake)+select(0.,3.7*brake,i.object.y>0.7);
        glow=vec3f(1.,0.009,0.002)*power*lamp(select(g.ends[car_id].z,g.ends[car_id].w,i.object.x>0.));
    }
    if (kind==4. || kind==5.) && abs(i.object.z)>1.77 {
        let side=select(0u,1u,i.object.x>0.);
        let front=i.object.z<0.;
        let intact=lamp(g.ends[car_id][side+select(2u,0u,front)]);
        let active_led=g.signals[car_id][side]*intact;
        let ax=abs(i.object.x);
        let outer=smoothstep(0.61,0.70,ax);
        let strip=select(1.-smoothstep(0.025,0.059,abs(i.object.y-0.862)),
            max(smoothstep(0.67,0.724,i.object.y),1.-smoothstep(0.45,0.56,i.object.y)),front);
        let led=0.91+0.09*cos(ax*446.);
        glow=mix(glow,vec3f(6.6,1.31,0.027)*led,outer*strip*active_led);
    }
    if kind==6. {
        if car_id==0u && g.instruments.w>0.5 {return mirror_surface(i.uv,i.object.x);}
        if g.prefs.y<0.5 {return vec4f(base,alpha);}
        // Outside the driver's seat use the reflected environment, never
        // the player's rear camera (also applies to cars in the rear feed).
        if use_probe {return vec4f(fog(probe_light(i.p,reflect(-v,n),0.07),p),1.);}
        let glass=environment(reflect(-v,n),0.11)*vec3f(0.73,0.82,0.9);
        return vec4f(fog(glass,p),1.);
    }
    if kind==7. {
        // Traffic never uses the player's route or reversing camera.
        if car_id==0u {return vec4f(fog(dashboard(i.uv),p),1.);}
        return vec4f(fog(vec3f(0.005,0.011,0.017),p),1.);
    }
    if(kind==12.){glow=base*(0.18+headlight(p)*3.2);}
    let c=pbr(n,v,base,metal,rough,p,local)*ao+glow;
    return vec4f(fog(c,p),alpha);
}
// Seven connected strips form a compressed floor and two ridges. The
// width stays in road metres, including in the near field of a drift.
@vertex fn tracks(i:Instance)->Vary{
    let uv=QUAD[i.idx%6u];
    let section=i.idx/6u+u32(uv.x);
    let cross_section=array<f32,8>(-0.19,-0.146,-0.118,-0.091,0.091,0.118,0.146,0.19);
    let heights=array<f32,8>(0.,0.94,0.56,0.,0.,0.56,0.94,0.);
    let x=cross_section[section];
    let a=i.root.xyz;let b=i.variation.xyz;
    let along=(b-a)/max(length(b-a),0.0001);
    let across=cross(along,vec3f(0.,1.,0.));
    let age=max(0.,g.eye.w-i.root.w);
    let fade=1.-smoothstep(14.,42.,age*(0.80+0.69*g.climate.x));
    let fresh=max(0.,i.variation.w)*fade;
    let berm=heights[section]*fresh*(0.027+0.011*sin(8.*mix(a.z,b.z,uv.y)));
    let p=mix(a,b,uv.y)+across*x+along*(uv.y-0.5)*0.008+vec3f(0.,berm,0.);
    return Vary(g.relative_vp*vec4f(p-g.car.xyz,1.),p,across,vec3f(i.variation.w*fade),vec4f(0.),vec2f(x,berm),vec3f(0.));
}
@fragment fn tread(i:Vary)->@location(0) vec4f{
    let x=abs(i.uv.x);
    let foot=fwidth(i.p.z);
    let fine=1.-smoothstep(0.015,0.085,foot);
    let fleck=noise(i.p.xz*32.)-0.5;
    let edge=x+0.013*fleck*fine;
    let line=abs(fract(i.p.z*11.4+x*6.92)-0.5);
    let tread=smoothstep(0.07,0.18,line)*(1.-smoothstep(0.074,0.113,x));
    let gap=smoothstep(0.004,0.009,abs(x-0.058));
    let print=mix(0.74,0.5+0.47*tread*gap+0.26*fleck,fine);
    let powder=step(0.,i.rgb.x);
    let berm=powder*smoothstep(0.11,0.145,edge);
    let bank=(0.61+0.22*sign(i.uv.x)*dot(i.n,g.sun.xyz)+fleck*0.15);
    let albedo=mix(vec3f(0.026,0.036,0.052),vec3f(0.97,1.,1.09)*bank,berm);
    let lit=albedo*(g.ambient.rgb*1.6+g.direct.rgb*0.14+headlight(i.p)*0.46);
    let opacity=abs(i.rgb.x)*mix(print,1.,berm)*(1.-smoothstep(0.138,0.19,edge));
    return vec4f(fog(lit,i.p),opacity);
}
struct Particle{@builtin(position) clip:vec4f, @location(0) uv:vec2f, @location(1) color:vec4f}
// A stack of fading puffs, advected with the wind shared by the conifers.
// Phase depends on the chimney position, never on the streaming slot.
@vertex fn chimney(@builtin(vertex_index) k:u32,@builtin(instance_index) id:u32)->Particle{
    let base=g.chimneys[id/34u];
    let j=f32(id%34u);
    let r=hash(vec2f(j,base.w));
    let age=fract(base.w+g.eye.w*0.175+(j+0.33*r)/34.);
    let gust=sin(base.w+g.eye.w*0.83-age*5.4);
    let wind=vec3f(g.air.y*0.65+0.43,0.,0.72);
    let swirl=vec3f(gust+1.6*(r-0.5),0.18*r,sin(j*2.3)+0.4*gust);
    let offset=wind*age*(1.9+age)+swirl*age+vec3f(0.,age*(9.6-age*2.9),0.);
    let p=base.xyz+offset;
    let clip=g.relative_vp*vec4f(p-g.car.xyz,1.);
    let q=QUAD[k]*2.-1.;
    let size=0.32+age*(1.55+1.6*r);
    let fade=(1.-smoothstep(100.,152.,distance(base.xyz,g.eye.xyz)))*smoothstep(0.,0.055,age);
    let alpha=fade*(1.-age)*(1.-age)*0.245;
    let smoke=g.ambient.rgb*(0.82+0.19*r)+g.direct.rgb*(0.10+0.06*r);
    return Particle(clip+vec4f(q*vec2f(1.05,1.76)*size,0.,0.),q,vec4f(smoke,alpha));
}
@vertex fn spray(@builtin(vertex_index) k:u32,@builtin(instance_index) id:u32)->Particle{
    // Four parts player, one per road user. Work in the same car-relative
    // coordinates as the wheels to avoid judder as world Z gets large.
    let owner=max(id%9u,3u)-3u;
    var origin=vec3f(0.);
    var velocity=g.motion.x;
    var forward=g.ahead.xyz;
    var brakes=g.ahead.w;
    var slip=g.motion.y;
    if owner!=0u {
        let driver=g.traffic[owner-1u];
        let car=g.models[9u+owner];
        origin=car[3].xyz;
        forward=-car[2].xyz;
        velocity=driver.z;
        brakes=driver.y;
        slip=0.;
        if driver.w<0.5 || dot(origin,origin)>85.*85. {
            return Particle(vec4f(0.,0.,-1.,1.),vec2f(0.),vec4f(0.));
        }
    }
    let a=f32(id);
    let r=vec4f(hash(vec2f(a,6.1)),hash(vec2f(7.7,a)),hash(vec2f(a,10.3)),hash(vec2f(3.6,a)));
    let digging=select(0.,g.winter.w*slip,owner==0u);
    let speed=max(smoothstep(0.7,30.,abs(velocity)),digging*0.53);
    let wet=g.climate.z>0.;
    let right=vec3f(-forward.z,0.,forward.x);
    let back=select(1.,-1.,velocity<0.);
    let side=select(-1.,1.,id%2u==0u);
    let wheel=select(0u,2u,back>0.)+select(0u,1u,side>0.);
    let snow=select(max(g.air.w*0.56,g.wheels[wheel].w),g.air.w*0.85,owner>0u);
    let density=select(snow,g.climate.x*0.58,wet);
    let cloud=r.w>0.48;
    let life=select(0.20+r.x*0.25,0.42+r.x*0.54,cloud);
    let t=fract(g.eye.w/life+r.z);
    let sec=t*life;
    // Detached powder loses forward momentum, then rolls into the
    // counter-rotating wakes of the rear wheels and drifts downwind.
    let wake=(1.-exp2(-sec*5.2))*speed;
    let arc=sec*(5.2+speed*2.7)+r.x*4.2;
    let swirl=sin(arc)*wake;
    let fan=0.075+sec*(0.66+1.6*speed+min(slip,1.)*1.6);
    let offset=side*(0.79+fan*(r.y-0.31)+swirl*0.29);
    let trail=1.46+sec*(1.48+abs(velocity)*(0.18+0.38*r.z));
    let loft=select(4.*t*(1.-t),wake*(1.-0.42*t),cloud);
    let h=0.052+loft*(0.082+r.z*0.73+min(1.,slip)*0.43+0.14*(1.-cos(arc)))*speed*select(1.,0.67,wet);
    let p=origin+right*offset+vec3f(g.air.y*sec*sec*0.48,h,0.)-forward*(trail*back);
    let clip=g.relative_vp*vec4f(p,1.);
    let uv=QUAD[k]*2.-1.;
    let size=select((0.008+0.019*r.z)*(1.-0.49*t),0.065+(0.37+0.51*r.x)*t,cloud);
    let fall=(1.-t)*(1.-t)*smoothstep(0.,0.09,t)*smoothstep(1.2,3.8,clip.w);
    let alpha=fall*speed*density*select(1.42,0.51,cloud)*(1.+0.7*min(1.,slip));
    let sunset=vec3f(0.14,0.037,0.008)*g.ambient.w;
    let lit=g.ambient.rgb*1.37+g.direct.rgb*0.064+sunset;
    let rear=vec3f(0.19,0.009,0.003)*(0.25+brakes)*(1.-g.sun.w)*(1.-t);
    let tint=lit*select(1.32,0.92+0.15*r.y,cloud)+rear;
    return Particle(clip+vec4f(uv*vec2f(1.33*size,1.56*size),0.,0.),uv,vec4f(tint,alpha));
}
@vertex fn flake(@builtin(vertex_index) k:u32,@builtin(instance_index) id:u32)->Particle{
    let t=g.eye.w;let a=f32(id);
    let r=vec3f(hash(vec2f(a,3)),hash(vec2f(7,a)),hash(vec2f(a,1)));
    let rain=g.climate.z>0.;
    let distant=id%5u==0u;
    let spin=t*(0.92+r.y*1.3)+r.z*41.;
    let gust=sin(t*0.86+53.*r.x);
    let eddy=vec3f(0.43*gust,0.16*sin(spin),0.29*cos(spin));
    let drift=vec3f(t*g.air.y,-t*select(1.28+r.y,12.,rain),t*0.25)+eddy;
    let extent=select(vec3f(32.,18.,32.),vec3f(60.,27.,60.),distant);
    let delta=(fract(r+(drift-g.eye.xyz)/extent)-0.5)*extent;
    let center=g.eye.xyz+delta;
    let uv=QUAD[k]*2.-1.;
    let w=select(0.009+0.022*r.x,0.005,rain)*select(1.,1.62,distant);
    let corner=g.relative_vp*vec4f((g.eye.xyz-g.car.xyz)+delta,1.);
    if corner.w<0.7 || any(abs(corner.xy)>vec2f(corner.w+0.38)){
        return Particle(vec4f(0.,0.,-1.,1.),uv,vec4f(0.));
    }
    // Project relative air velocity through the actual view so flake
    // streaks radiate from the vanishing point, even when looking sideways.
    let air=vec3f(g.air.y+0.43*cos(spin),-select(1.28+r.y,12.,rain),0.25)-g.ahead.xyz*g.motion.x;
    let motion=g.relative_vp*vec4f(air,0.);
    let tangent=motion.xy-corner.xy*(motion.w/corner.w);
    let len=max(length(tangent),0.0001);
    let parallel=tangent/len;
    let across=vec2f(-parallel.y,parallel.x);
    let stretch=min(select(0.104,0.22,rain),len*select(0.0026,0.006,rain));
    let xy=across*w*uv.x+parallel*(w*1.34+stretch)*uv.y;
    let fade=smoothstep(1.15,3.,corner.w)*(1.-smoothstep(extent.x*0.33,extent.x*0.5,length(delta)));
    let beam=headlight(center);
    let c=vec3f(0.79,0.87,1.0)*(g.sun.w+0.14)+beam*1.28/(1.+beam*0.68);
    let alpha=fade*select(0.62+0.28*cos(spin),0.73,rain)*select(1.,0.59,distant);
    return Particle(corner+vec4f(xy,0.,0.),uv,vec4f(c,alpha));
}
@fragment fn snow(i:Particle)->@location(0) vec4f{
    let a=(1.-smoothstep(0.14,1.,length(i.uv)))*i.color.a;
    return vec4f(i.color.rgb,a*0.87);
}
