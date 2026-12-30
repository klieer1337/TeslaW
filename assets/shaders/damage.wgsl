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
    let up=fold*(0.064*hood-0.046+0.018*rib)+buckle*0.184;
    let offset=vec3f(-sign(p.x)*door*(0.108+0.052*rib+0.022*sin(7.*p.z)),
        up,-sign(p.z)*end*(0.14+0.17*end+0.041*crease+0.067*rib)*(1.-0.51*arch));
    let bent=vec3f(0.17*end*crease,0.25*rib*(end+door),0.18*(crease*fold+door*sin(7.*p.z))+0.55*buckle);
    return mat2x3f(p+offset,normalize(n+bent));
}

// Torn paint edges, exposed primer and fine streaks stay attached to the car.
fn abrasion(p:vec3f,id:u32)->vec2f{
    let load=panel_load(p,id);
    let edge=load.x*smoothstep(1.77,2.19,abs(p.z));
    let side=load.y*smoothstep(0.61,0.85,abs(p.x))*(1.-smoothstep(1.2,2.18,abs(p.z)));
    let damage=max(edge,side);
    if(damage<0.015){return vec2f(0.);}
    let u=select(p.z,p.x,edge>side);
    let v=p.y+0.015*u+0.006*sin(u*3.1)+0.003*sin(u*7.9+0.4);
    let grain=noise(vec2f(3.9*u,254.*v));
    let flake=noise(vec2f(116.*u,177.*v));
    let chipped=noise(vec2f(3.5*u,6.4*v));
    let width=0.052+0.22*damage;
    let mask=1.-smoothstep(0.,width,abs(v-0.54));
    let cut=1.-smoothstep(0.001,0.009,abs(v-0.56+0.004*flake));
    let gouge=mask*0.33+grain*0.36+chipped*0.29+flake*0.24;
    let primer=max(cut*mask,smoothstep(0.82,1.,gouge))*smoothstep(0.,0.22,damage);
    let metal=primer*smoothstep(0.58,0.82,grain+0.16*(flake-0.5)+0.25*cut);
    return vec2f(primer,metal);
}

// Branching radial cracks and irregular circumferential fractures on the struck pane.
fn fracture(p:vec3f,id:u32)->f32{
    if(p.y<0.8 || p.y>1.46){return 0.;}
    let side=abs(p.x)>0.735;
    let pair=select(select(g.ends[id].xy,g.ends[id].zw,p.z>0.),
                    select(g.sides[id].xy,g.sides[id].zw,p.x>0.),side);
    let stress=max(pair.x,pair.y);
    if(stress<0.36){return 0.;}
    let cx=select(-0.36,0.36,pair.y>pair.x);
    let uv=select(vec2f(p.x-cx,(p.y-1.10)*1.78),vec2f(p.z-cx,p.y-1.08),side);
    let radius=length(uv);
    let reach=(stress-0.33)*0.92;
    if(radius>reach){return 0.;}
    let jitter=noise(uv*62.)-0.5;
    let theta=atan2(uv.y,uv.x+0.00001);
    let ray=theta*2.22817+0.24*sin(theta*5.+1.)+0.09*sin(36.*radius+theta*3.)+0.12*jitter;
    let spoke=abs(fract(ray)-0.5)*radius;
    let arc=abs(fract(radius*21.+0.26*sin(theta*6.)+0.49*jitter)-0.5);
    let ring=(1.-smoothstep(0.012,0.072,arc))*(1.-smoothstep(0.03,0.21,radius));
    let star=1.-smoothstep(0.0014,0.0065,spoke);
    return max(star,ring)*(1.-smoothstep(reach*0.45,reach,radius))*smoothstep(0.36,0.62,stress);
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
