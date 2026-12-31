// Only clear foreground props during the pause orbit. Keep their road shadows.
fn obscures_inspection(p:vec3f)->bool{
    if(g.instruments.z<0.5){return false;}
    let eye=g.eye.xyz-g.car.xyz;
    return dot(p-g.car.xyz,eye)>0. && distance(p,g.eye.xyz)<length(eye)+1.2;
}

// Body-space crush zones shared by the main view, shadows and the rear view.
fn damaged(id:u32)->bool{
    return any(g.ends[id]>vec4f(0.)) || any(g.sides[id]>vec4f(0.));
}
fn lamp(level:f32)->f32{
    return 1.-smoothstep(0.27,0.61,level);
}
fn panel_load(p:vec3f,id:u32)->vec2f{
    let e=select(g.ends[id].xy,g.ends[id].zw,p.z>0.);
    let s=select(g.sides[id].xy,g.sides[id].zw,p.x>0.);
    return vec2f(mix(e.x,e.y,smoothstep(-0.57,0.57,p.x)),mix(s.x,s.y,smoothstep(-0.85,0.85,p.z)));
}
fn crumple(p:vec3f,n:vec3f,id:u32)->mat2x3f{
    let load=panel_load(p,id);
    let arch=smoothstep(0.46,0.77,abs(p.x))*(1.-smoothstep(0.55,0.89,p.y));
    let end=load.x*smoothstep(1.18+0.58*arch,2.32,abs(p.z));
    let side=load.y*smoothstep(0.49,0.84,abs(p.x))*(1.-smoothstep(0.66,1.63,abs(p.z)));
    let crease=1.-smoothstep(0.,0.22,abs(abs(p.z)-1.81+0.28*p.x-0.18*abs(p.x)));
    let rib=1.-smoothstep(0.,0.11,abs(p.y-0.52+0.15*p.x-0.056*p.z));
    let door=side*(1.-smoothstep(0.67,1.10,p.y))*smoothstep(0.14,0.41,p.y);
    let hood=smoothstep(0.51,0.89,p.y)*(1.-smoothstep(0.6,0.91,abs(p.x)));
    // Shorten the crush box, lift the hood and fold the lower bumper inwards.
    let fold=end*end;
    let buckle=load.x*load.x*hood*crease*smoothstep(1.02,1.53,abs(p.z));
    // Anchor the folds below the window seal and soften the rear deck
    // where its curved panel meets the fixed parcel shelf.
    let lift=select(0.146,0.072,p.z>0.)*(1.-smoothstep(0.86,1.08,p.y));
    let up=fold*(0.064*hood-0.046+0.018*rib)+buckle*lift;
    let offset=vec3f(-sign(p.x)*door*(0.108+0.052*rib+0.022*sin(7.*p.z)),
        up,-sign(p.z)*end*(0.14+0.17*end+0.041*crease+0.067*rib)*(1.-0.51*arch));
    let bent=vec3f(0.17*end*crease,0.25*rib*(end+door),0.18*(crease*fold+door*sin(7.*p.z))+0.55*buckle);
    let hub_id=select(0u,2u,p.z>0.)+select(0u,1u,p.x>0.);
    let hub=g.wheels[hub_id].xyz;
    let radial=p.yz-hub.yz;
    let well=length(radial);
    let lip=smoothstep(0.60,0.725,abs(p.x))*(1.-smoothstep(0.422,0.657,well));
    if lip<=0. {return mat2x3f(p+offset,normalize(n+bent));}
    // The arch is torn backwards by the wheel carrier. Keep its residual
    // set independent of suspension bounce. Buckle the outer skin over
    // the wheel, then roll the edges away from the actual tyre envelope.
    let shift=select(vec3f(0.),g.hubs[hub_id].xyz-hub,id==0u);
    let stress=max(max(load.x,load.y),select(0.,g.rims[hub_id].z,id==0u));
    let dir=radial/max(0.001,well);
    let hit=0.36+0.64*smoothstep(-0.81,0.41,dir.y*sign(p.z)*0.73+dir.x*0.47);
    let strain=stress*stress*hit;
    let bend=sin(21.*radial.y+12.*radial.x+sign(p.z)*0.94);
    let kink=1.-smoothstep(0.0,0.067,abs(radial.y+sign(p.z)*(0.57*radial.x-0.18)));
    let roll=0.028*abs(bend)+0.029*kink;
    let buckle_x=sign(p.x)*strain*(0.036*bend-0.048*kink-0.017);
    let folded=vec3f(shift.x*0.60+buckle_x,dir*roll*strain+vec2f(0.,shift.z));
    let rib_n=vec3f(0.,bend*0.44-kink*0.43,kink*0.55+bend*0.34)*strain;
    return mat2x3f(p+mix(offset,folded,lip),normalize(n+mix(bent,rib_n,lip)));
}

// Torn paint edges, exposed primer and fine streaks stay attached to the car.
fn abrasion(p:vec3f,id:u32)->vec2f{
    let load=panel_load(p,id);
    let edge=load.x*smoothstep(1.77,2.19,abs(p.z));
    let side=load.y*smoothstep(0.61,0.85,abs(p.x))*(1.-smoothstep(1.2,2.18,abs(p.z)));
    let arch=length(p.yz-g.wheels[select(0u,2u,p.z>0.)].yz);
    let seam=(1.-smoothstep(0.398,0.54,arch))*smoothstep(0.67,0.84,abs(p.x))*max(load.x,load.y);
    let damage=max(max(edge,side),seam);
    if(damage<0.015){return vec2f(0.);}
    let u=select(p.z,p.x,edge>max(side,seam));
    let v=p.y+0.015*u+0.006*sin(u*3.1)+0.003*sin(u*7.9+0.4);
    let grain=noise(vec2f(3.9*u,254.*v));
    let flake=noise(vec2f(116.*u,177.*v));
    let chipped=noise(vec2f(3.5*u,6.4*v));
    let width=0.052+0.22*damage;
    let mask=max(1.-smoothstep(0.,width,abs(v-0.54)),seam);
    let cut=1.-smoothstep(0.001,0.009,abs(v-0.56+0.004*flake));
    let gouge=mask*0.33+grain*0.36+chipped*0.29+flake*0.24;
    let primer=max(cut*mask,smoothstep(0.82,1.,gouge))*smoothstep(0.,0.22,damage);
    let metal=primer*smoothstep(0.58,0.82,grain+0.16*(flake-0.5)+0.25*cut);
    return vec2f(primer,metal);
}

// Fracture coordinates stay attached to the original glass even when
// the door skin moves. A new hit extends the same branches and holes.
fn radial_cracks(uv:vec2f,stress:f32,seed:f32)->f32{
    if stress<0.32 {return 0.;}
    let radius=length(uv);
    let reach=(stress-0.31)*0.98;
    if radius>=reach {return 0.;}
    let jitter=noise(uv*86.+seed)-0.5;
    let theta=atan2(uv.y,uv.x+0.00001);
    let ray=theta*2.22817+seed+0.24*sin(theta*5.+1.)+0.09*sin(36.*radius+theta*3.)+0.12*jitter;
    let spoke=abs(fract(ray)-0.5)*radius;
    let arc=abs(fract(radius*21.+0.26*sin(theta*6.)+0.49*jitter)-0.5);
    let ring=(1.-smoothstep(0.012,0.072,arc))*(1.-smoothstep(0.03,0.21,radius));
    let star=1.-smoothstep(0.0014,0.0065,spoke);
    return max(star,ring)*(1.-smoothstep(reach*0.45,reach,radius))*smoothstep(0.32,0.62,stress);
}

// Each cell is a fixed piece of tempered glass. Its centre determines
// whether it has fallen out. The nearest two sites give the crack edge.
fn side_break(uv:vec2f,stress:f32,seed:f32)->f32{
    let star=radial_cracks(uv,stress,seed);
    if stress<0.49 {return star;}
    let q=uv*vec2f(47.,55.)+seed;
    let cell=floor(q);
    let f=fract(q);
    var first=8.;
    var second=8.;
    var delta=vec2f(0.);
    for(var y=-1;y<=1;y++){
        for(var x=-1;x<=1;x++){
            let tile=vec2f(f32(x),f32(y));
            let id=cell+tile;
            let v=tile+0.11+0.78*vec2f(hash(id),hash(id+vec2f(17.,21.)))-f;
            let d=dot(v,v);
            if d<first {second=first;first=d;delta=v;}
            else {second=min(second,d);}
        }
    }
    let piece=uv+delta/vec2f(47.,55.);
    let grain=noise(piece*vec2f(13.,19.)+seed);
    let wave=noise(piece*vec2f(5.,9.)+seed);
    let spread=length(piece*vec2f(0.45,1.08));
    let reach=(stress-0.62)*0.97;
    let distance_to_hit=spread+0.108*(grain-0.5)+0.13*(wave-0.5);
    // Retain a fractured skirt by the lower rubber until further impacts.
    let held=smoothstep(0.082,0.229,-piece.y)*(0.23+0.17*grain);
    let gap=distance_to_hit+held-reach;
    if stress>0.62 && gap<0. {return -1.;}
    let web=1.-smoothstep(0.009,0.071,sqrt(second)-sqrt(first));
    let shattered=smoothstep(0.49,0.73,stress)*(1.-smoothstep(0.04,0.35,gap));
    let edge=1.-smoothstep(0.,0.033,gap);
    return max(star,shattered*(web*(0.5+0.28*grain)+0.18*edge+0.032*wave));
}

fn fracture(p:vec3f,id:u32,pane:f32)->f32{
    if pane>=4. {
        // The GLB has one continuous mesh per side. Split under the
        // inclined B pillar, never at the cropped outer tips of a pane.
        let rear=p.z>0.30+0.27*(p.y-0.96);
        let k=select(0u,2u,p.x>0.)+select(0u,1u,rear);
        let stress=g.sides[id][k]+0.42*g.glass_repeat[id][k];
        if stress<0.32 {return 0.;}
        let origin=g.glass_origin[id][k];
        let seed=5.1*f32(k)+origin*7.71;
        let center=vec2f(select(-0.175,0.776,rear)+origin,1.142+0.046*sin(seed*3.1));
        if pane==5. {
            return side_break(p.zy-vec2f(1.37,1.12),stress*0.77,seed+7.);
        }
        return side_break(p.zy-center,stress,seed);
    }
    // Laminated front and rear glass keeps both fracture sites.
    if pane==2. {return 0.;}
    let rear=pane==3.;
    let pair=select(g.ends[id].xy,g.ends[id].zw,rear);
    let uv=vec2f(p.x,select((p.z+0.81)*1.07,p.z-1.54,rear));
    return max(radial_cracks(uv-vec2f(-0.37,-0.10),pair.x,0.28),
               radial_cracks(uv-vec2f(0.34,0.055),pair.y,0.93));
}

// Analytic trajectories. A burst remains at the collision point while the car moves.
@vertex fn debris(@builtin(vertex_index) k:u32,@builtin(instance_index) index:u32)->Particle{
    let id=f32(index);
    let r=vec4f(hash(vec2f(id,23)),hash(vec2f(id,39)),hash(vec2f(id,71)),hash(vec2f(id,59)));
    let grind=g.scrape.w>0. && index%3u==0u;
    let power=select(clamp(g.impulse.w/13.,0.,1.),g.scrape.w,grind);
    let hot=grind || r.w<select(0.19,0.65,g.drift.w>0.5);
    let life=select(0.62+1.02*r.z,0.14+r.z*0.34,hot);
    let t=select(g.impact.w,life*fract(g.eye.w/life+r.x),grind);
    let uv=QUAD[k]*2.-1.;
    if(t>=life || power<0.04 || r.y>0.12+power || (hot && power<0.2 && !grind)){
        return Particle(vec4f(0.,0.,-1.,1.),uv,vec4f(0.));
    }
    let origin=select(g.impact.xyz,g.scrape.xyz,grind);
    let base=g.impulse.xyz;
    let tangent=vec3f(-base.z,0.,base.x);
    let speed=(1.8+power*7.5)*(0.35+0.65*r.z);
    let launch=select(g.drift.xyz*0.35+speed*(base*(r.x-0.31)+tangent*(r.y*2.-1.)),
                      -g.ahead.xyz*g.motion.x*0.73+vec3f(0.7,0.,0.7)*(r.z-0.5),grind);
    let vy=select(speed*(r.x-0.14)*0.73,2.*r.y-0.7,grind);
    let land=(vy+sqrt(vy*vy+10.59))/9.81;
    let bounce=max(0.,t-land);
    let height=select(vy*t-4.905*t*t,-0.54+max(0.,(9.81*land-vy)*0.32*bounce-4.905*bounce*bounce),t>land);
    let center=origin+launch*(min(t,land)+0.39*bounce)+vec3f(0.,height,0.);
    let clip=g.vp*vec4f(center,1.);
    let spin=39.*t+53.*r.z;
    let projected=(g.vp*vec4f(launch+vec3f(0.,vy-9.81*t,0.),0.)).xy;
    let axis=select(vec2f(cos(spin),sin(spin)),normalize(projected+vec2f(0.0001)),hot);
    let width=select(0.018+0.044*r.x,0.006+0.007*r.y,hot);
    let size=select(width*(1.3+r.z),0.065+0.14*r.x,hot);
    let q=uv.x*axis*size+uv.y*vec2f(-axis.y,axis.x)*width;
    let chip=select(vec3f(0.035,0.043,0.056),vec3f(0.72,0.88,1.04),r.w>0.77);
    let color=select(chip*(0.18+g.sun.w)*(0.70+0.46*cos(spin)),vec3f(6.5,1.45+1.84*r.y,0.17),hot);
    let fade=(1.-smoothstep(life*0.42,life,t))*smoothstep(0.36,1.5,clip.w);
    return Particle(clip+vec4f(q,0.,0.),uv,vec4f(color,fade));
}
@fragment fn shard(i:Particle)->@location(0) vec4f{
    let p=i.uv;
    let edge=select(abs(p.y)+abs(p.x*0.49+0.19)+0.17*p.x,length(p),i.color.r>2.);
    return vec4f(i.color.rgb,i.color.a*(1.-smoothstep(0.54,1.,edge)));
}
