// Single instanced pass over the existing traffic LOD and its glass.
// All transforms are relative to the player. No world lighting or textures.
struct Mini {
    @builtin(position) pos: vec4f,
    @location(0) normal: vec3f,
    @location(1) local: vec3f,
    @location(2) @interpolate(flat) paint: vec4f,
    @location(3) @interpolate(flat) lights: vec4f,
    @location(4) @interpolate(flat) material: vec4f,
}
@vertex fn project_car(
    @location(0) p:vec3f, @location(1) n:vec3f, @location(2) base:vec3f,
    @location(3) props:vec4f, @location(5) x:vec4f, @location(6) y:vec4f,
    @location(7) z:vec4f, @location(8) w:vec4f,
    @location(9) paint:vec4f, @location(10) lights:vec4f
)-> Mini {
    return Mini(mat4x4f(x,y,z,w)*vec4f(p,1.), n, p, paint, lights, vec4f(base,props.z));
}
@fragment fn shade_car(i:Mini)->@location(0) vec4f {
    let n=normalize(i.normal);
    let kind=i.material.w;
    let sun=clamp(dot(n,vec3f(-0.49,0.82,0.29)),0.,1.);
    let sky=smoothstep(-0.42,0.84,n.y);
    let rim=pow(1.-abs(n.z),4.);
    let reflection=0.24*smoothstep(0.52,0.97,sky)+0.13*rim;
    var c=sqrt(i.material.rgb)*(0.31+sun*0.49)+0.05;
    if kind==1. {
        c=i.paint.rgb*(0.6+0.38*sun)+reflection*0.64;
        c+=vec3f(0.16)*smoothstep(0.7,0.99,sun);
    } else if kind==2. || kind==3. {
        c=vec3f(0.068,0.092,0.126)+vec3f(0.14,0.17,0.205)*sky;
        c+=0.18*sun*sun+0.065*smoothstep(-0.05,0.4,i.local.x-i.local.z*0.48);
    } else if kind==9. {
        c=vec3f(0.056,0.065,0.082)+0.08*sky;
    }
    let tail=i.local.z>1.91 && i.local.y>0.76 && i.local.y<0.96 && abs(i.local.x)>0.42;
    let front=i.local.z< -1.78 && i.local.y>0.59 && i.local.y<0.8;
    if kind==5. || (tail && kind!=1.) {
        c=mix(vec3f(0.68,0.045,0.067),vec3f(1.,0.19,0.12),i.paint.a);
    } else if front && (kind==2. || kind==4.) {
        c=vec3f(0.85,0.91,1.);
    }
    if tail && i.paint.a>0. && abs(i.local.y-0.88)<0.038 {c=vec3f(1.,0.16,0.08);}
    if (tail || front) && abs(i.local.x)>0.63 && select(i.lights.x,i.lights.y,i.local.x>0.)>0.5 {
        c=vec3f(1.,0.62,0.06);
    }
    // A monochrome finish makes other vehicles distinct from the player's paint.
    if i.lights.z<0.5 && kind!=5. && !tail && !front {
        c=mix(c,vec3f(0.48,0.50,0.54),0.36);
    }
    return vec4f(c,1.);
}
