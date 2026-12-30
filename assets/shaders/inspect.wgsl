// Loaded only by visual-tools. Uses the production vertex transforms,
// road material, depth comparison, atlas, cascade projections and LOD range.
@fragment fn inspect_mesh(i:Vary)->@location(0) vec4f {
    if MODE >= 10u {discard;}
    let road=road_material(i.uv,fwidth(i.uv),g.air.w,g.climate.z);
    let kind=i.props.z;
    let land=kind==10.;
    let n=normalize(i.n+select(vec3f(0.),vec3f(road.slope.x,0.,-road.slope.y),land));
    var color=vec3f(0.06,0.085,0.11);
    if MODE==1u {
        color=n*0.5+0.5;
    } else if MODE==2u {
        // R = roughness, G = metallic, B = material id/13 before lighting.
        color=vec3f(select(i.props.x,road.roughness,land),select(i.props.y,0.,land),kind/13.);
    } else if MODE==3u {
        let world=i.p+g.car.xyz;
        let near=(g.near_sun*vec4f(world,1.)).xy;
        let far=(g.far_sun*vec4f(world,1.)).xy;
        let edge=vec2f(max(abs(near.x),abs(near.y)),max(abs(far.x),abs(far.y)));
        let tint=mix(vec3f(0.22,0.95,0.87),vec3f(1.,0.61,0.19),smoothstep(0.85,0.98,edge.x));
        color=mix(tint,vec3f(0.42),smoothstep(0.86,0.99,edge.y))*(0.14+0.86*shadow(world+n*0.012));
    } else if MODE==4u && kind<10. {
        let id=u32(i.props.w);
        let pos=g.models[9u+id][3].xyz;
        let far=id>0u && distance(pos,g.eye.xyz-g.car.xyz)>LOD_METRES;
        color=select(vec3f(0.3,1.,0.63),vec3f(1.,0.38,0.14),far);
        if kind==2. || kind==3. {color=vec3f(0.3,0.59,1.);}
    } else if MODE==5u {
        color=select(vec3f(0.18,0.52,0.65),vec3f(0.95,0.88,0.63),kind<10.);
    } else if MODE==7u {
        color=pow(max(select(i.rgb,road.albedo,land),vec3f(0.)),vec3f(1./2.2));
    }
    return vec4f(color,1.);
}

@fragment fn inspect_tree(i:Vary)->@location(0) vec4f {
    let c=textureSampleBias(spruce,linear_s,i.uv,g.prefs.z);
    if MODE>=10u || MODE==5u || c.a<0.42 || tree_dither(i.clip.xy)<i.props.x {discard;}
    if MODE==4u {return vec4f(0.73,0.61,0.26,1.);}
    if MODE==7u {return vec4f(pow(c.rgb,vec3f(1./2.2)),1.);}
    return vec4f(0.09,0.13,0.16,1.);
}

@fragment fn inspect_sky(i:Screen)->@location(0) vec4f {
    let size_px=vec2u(round(2./fwidth(i.uv)));
    let aspect=f32(size_px.x)/f32(size_px.y);
    let border=vec4f(0.023,0.033,0.05,1.);
    if MODE>=30u {
        // Four square, unfiltered views. RG = slopes, B = relief, A = roughness.
        let layer=i32(max(MODE,30u)/10u)-3;
        let mip=i32(MODE%10u);
        // Integer pixel centres make a texel boundary deterministic on every quad.
        let panel=max(size_px/2u,vec2u(1u));
        let side=min(panel.x,panel.y);
        let pixel=vec2u(i.clip.xy);
        let quadrant=pixel/panel;
        let local=pixel%panel;
        let origin=(panel-side)/2u;
        if any(quadrant>vec2u(1u)) || any(local<origin) || any(local>=origin+side) {return border;}
        let pos=((local-origin)*2u+1u)*textureDimensions(surfaces,mip)/(2u*side);
        let data=textureLoad(surfaces,pos,layer,mip);
        let channel=quadrant.y*2u+quadrant.x;
        return vec4f(vec3f(data[channel]),1.);
    }
    if MODE>=10u {
        // Keep the native aspect ratio of both the tree and branch atlas.
        let size=vec2f(select(textureDimensions(spruce),textureDimensions(bough_tex),MODE>=20u));
        let ratio=0.5*aspect*size.y/size.x;
        let uv=vec2f(fract(i.uv.x+1.)-0.5,-0.5*i.uv.y)*max(vec2f(1.),vec2f(ratio,1./ratio))+0.5;
        if any(uv<vec2f(0.)) || any(uv>=vec2f(1.)) {return border;}
        let level=f32(MODE%10u);
        var c=textureSampleLevel(spruce,linear_s,uv,level);
        if MODE>=20u {c=textureSampleLevel(bough_tex,linear_s,uv,level);}
        let tiles=floor(uv*32.);
        let bg=select(0.09,0.17,(u32(tiles.x+tiles.y)&1u)==1u);
        let color=mix(vec3f(bg),pow(c.rgb,vec3f(1./2.2)),c.a);
        return vec4f(select(color,vec3f(c.a),i.uv.x>0.),1.);
    }
    return border;
}

@fragment fn inspect_conifer(i:Vary)->@location(0) vec4f{
    let leaf=textureSampleBias(bough_tex,linear_s,i.uv,-0.32);
    let wood=textureSample(surfaces,tiled,i.uv,2);
    if MODE>=10u || MODE==5u || (i.props.z==15. && leaf.a<0.4) || tree_dither(i.clip.xy)>=i.props.x {discard;}
    var c=vec3f(0.15,0.58,0.27);
    if MODE==1u {c=normalize(i.n)*0.5+0.5;}
    if MODE==3u {c*=0.12+shadow(i.p+g.sun.xyz*0.026);}
    if MODE==4u {c=vec3f(0.12,0.68,0.53);}
    if MODE==7u {
        let bark=vec3f(0.138,0.084,0.058)*(wood.b*2.);
        c=pow(select(bark,leaf.rgb,i.props.z==15.),vec3f(1./2.2));
    }
    return vec4f(c,1.);
}
