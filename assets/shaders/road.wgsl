// Road UV = lateral offset and station in metres. Colours are linear.
// Use the continuous UV footprint, never a derivative of a wrapped dash mask.
struct RoadMaterial {
    albedo: vec3f,
    roughness: f32,
    slope: vec2f,
    film: f32,
}

fn stripe(distance_to_axis: f32, pixel: f32) -> f32 {
    // Area of a 12 cm stripe under a box filter, including subpixel lines.
    let width = max(pixel, 0.012);
    let hi = min(distance_to_axis + width * 0.5, 0.06);
    let lo = max(distance_to_axis - width * 0.5, -0.06);
    return max(hi - lo, 0.) / width;
}

fn paint_mask(uv: vec2f, pixel: vec2f) -> f32 {
    let d = abs(uv.x);
    let edge = stripe(abs(d - 7.44), pixel.x);
    let center_line = stripe(abs(d - 0.13), pixel.x);
    let along = abs(fract((uv.y + 4.) / 9. - 0.215 + 0.5) - 0.5);
    let blur = clamp(pixel.y / 18., 0.001, 0.21);
    let dash = 1. - smoothstep(0.215 - blur, 0.215 + blur, along);
    let duty = mix(dash, 0.43, smoothstep(2., 9., pixel.y));
    return max(max(edge, center_line), stripe(abs(d - 3.72), pixel.x) * duty);
}

fn road_material(uv: vec2f, pixel: vec2f, cover: f32, temp: f32) -> RoadMaterial {
    let d = abs(uv.x);
    let footprint = max(pixel.x, pixel.y);
    // Suppress unresolved detail before it can perturb normals or snow coverage.
    // The packed maps are linear data. Sampling in road metres keeps the
    // aggregate and the wind-blown crust fixed across streamed chunk borders.
    let aggregate = textureSample(surfaces, tiled, uv * 0.585, 0);
    let crystal = textureSample(surfaces, tiled, uv * 0.46, 1);
    let drift_map = textureSample(surfaces, tiled, uv * vec2f(0.127, 0.086), 1);
    let wind = noise(uv * vec2f(0.72, 0.29)) - 0.5;
    let streak = (noise(uv * vec2f(9.2, 0.76)) - 0.5) * (1. - smoothstep(0.05, 0.19, pixel.x));
    var clumps = 0.;
    var crust = 0.;
    var grains = 0.;
    if footprint < 0.24 {
        clumps = (noise(uv * 5.3 + wind) - 0.5) * (1. - smoothstep(0.045, 0.24, footprint));
    }
    if footprint < 0.075 {
        crust = (noise(uv * vec2f(32., 16.) + clumps) - 0.5) * (1. - smoothstep(0.02, 0.075, footprint));
    }
    if footprint < 0.027 {
        grains = (noise(uv * 79.) - 0.5) * (1. - smoothstep(0.006, 0.027, footprint));
    }
    let grit = 0.22 * streak + 0.27 * clumps + 0.24 * crust + 0.14 * grains + 0.52 * (crystal.b - 0.5) + 0.54 * (drift_map.b - 0.5);

    // Centres and coverage thresholds follow engine_core::road::Surface::at.
    let shoulder = smoothstep(7.56, 8.04, d + 0.31 * grit + 0.18 * wind);
    let bank = smoothstep(8.15, 9.9, d + 0.35 * wind);
    let lane = d - select(1.86, 5.58, d > 3.72);
    let wander = 0.105 * (noise(vec2f(floor(d / 3.72), uv.y * 0.057)) - 0.5);
    let rut_dist = abs(abs(lane - wander) - 0.79);
    let rut = 1. - smoothstep(0.13, 0.43, rut_dist + 0.32 * grit + 0.15 * wind);
    let thaw = smoothstep(-1.5, 1.5, temp);
    let damp = max(thaw, smoothstep(0.02, 0.13, cover));
    let accumulation = cover + min(cover, 0.48) * (0.52 * wind + 1.42 * grit - 0.21 * thaw);
    let between = smoothstep(0.07, 0.44, accumulation);
    let in_rut = smoothstep(0.34, 0.80, accumulation);
    let snow = max(shoulder, mix(between, in_rut, rut));
    let compressed = (1. - shoulder) * (0.36 + 0.64 * rut);
    let slush = thaw * (1. - 0.68 * bank);

    // The dark bitumen in the gaps has a different response from exposed stones.
    let mineral = smoothstep(0.16, 0.77, aggregate.b);
    let grit_color = mix(vec3f(0.033, 0.038, 0.046), vec3f(0.103, 0.116, 0.129), mineral);
    let stone = grit_color * (1. + 0.5 * grit + 0.15 * grains + 0.25 * wind);
    let asphalt = stone * (1. - damp * (0.38 + 0.10 * rut));
    let paint = paint_mask(uv, pixel) * clamp(0.82 + grit + 0.8 * (aggregate.b - 0.45), 0., 1.);
    let painted = mix(asphalt, vec3f(0.66, 0.65, 0.57) * (1. - 0.27 * damp), paint);
    let clean = vec3f(0.79, 0.84, 0.88) * clamp(0.92 + 0.18 * wind + 0.48 * grit + 0.42 * (crystal.b - 0.5), 0.57, 1.16);
    let crust_n = (crystal.rg - 0.5) * 0.96 + (drift_map.rg - 0.5) * 1.21;
    let slope = vec2f(grains + 0.40 * streak + 0.53 * crust, crust + 0.36 * clumps - 0.56 * grains);
    if d>10.1 {
        return RoadMaterial(clean,clamp(0.91-0.26*slush+0.08*grit+0.23*(crystal.a-0.5),0.1,0.98),crust_n+slope*0.091,0.);
    }
    // Tyre impressions in soft snow. Filter the chevrons before they reach
    // one pixel, using the longitudinal footprint to avoid moire at speed.
    let teeth = abs(fract(uv.y * 9.3 + rut_dist * 6.4 + 0.22 * wind) - 0.5);
    let imprint = (1. - smoothstep(0.014, 0.069, pixel.y))
        * (1. - smoothstep(0.08, 0.133, rut_dist + grit * 0.072))
        * smoothstep(0.095, 0.22, teeth) * (0.62 + 0.7 * wind);
    let powder = clean * (1. - compressed * 0.43 - slush * 0.38) * (1. - imprint * 0.28);
    let verge = vec3f(0.48, 0.48, 0.45) * (0.93 + 0.55 * grit);
    let drift = mix(verge, clean, bank);
    var base = mix(painted, mix(powder, drift, shoulder), snow);
    // Sheet water gathers in long hollows. Keep the high-frequency
    // grit out of the reflecting surface except at the fractured edge.
    let hollow=noise(uv*vec2f(0.65,0.28)+wind*0.36)+0.085*(aggregate.b-0.5)+0.078*grit;
    let pool=smoothstep(0.51,0.62,hollow)*thaw*(1.-snow)*(1.-shoulder);
    let puddles = max(pool,damp * smoothstep(0.44, 0.71, aggregate.a + 0.4 * wind - 0.14 * grit));
    let pavement_rough = mix(0.82, 0.46 - 0.105 * rut, damp) + 0.18 * grit
        + 0.29 * (aggregate.a - 0.5) - 0.16 * puddles;
    let snow_rough = 0.91 - 0.27 * compressed - 0.26 * slush + 0.08 * grit + 0.23 * (crystal.a - 0.5);
    var rough = mix(pavement_rough, snow_rough, snow);

    // The icy interval ends at station 0 modulo 730 m. A signed distance
    // around its centre keeps the transition continuous across negative s.
    let from_mid = abs(fract((uv.y + 16.5) / 730. + 0.5) - 0.5) * 730.;
    let freeze = 1. - smoothstep(-0.7, 0., temp);
    let ice = freeze * (1. - shoulder) * (1. - 0.78 * snow)
        * (1. - smoothstep(15., 18., from_mid + 2.4 * grit));
    let frost = clamp(0.42 + 0.43 * wind + 0.65 * grit + 0.18 * snow, 0., 1.);
    base = mix(base, mix(painted, vec3f(0.32, 0.40, 0.47), frost), ice);
    rough = mix(rough, 0.155 + 0.24 * frost, ice);
    let tarmac = (aggregate.rg - 0.5) * (0.76 - damp * 0.24 - puddles * 0.38);
    let relief = mix(tarmac, crust_n * (1. - 0.46 * compressed), snow) + slope * 0.091;
    var ripple=vec2f(0.);
    if pool>0.01 && footprint<0.095 && g.water.w>0.5 {
        // Phase varies by road cell and cannot slide along with the car.
        let cell=uv*3.1;
        let seed=hash(floor(cell));
        let phase=fract(g.eye.w*1.82+seed*17.);
        let q=fract(cell)-0.5+vec2f(seed-0.5,fract(seed*53.)-0.5)*0.19;
        let radius=length(q);
        let ring=radius-0.39*phase;
        ripple=q/max(0.01,radius)*cos(88.*ring)*exp2(-390.*ring*ring)*(1.-phase)
            *smoothstep(0.,0.14,phase)*0.039*g.climate.x*(1.-smoothstep(0.008,0.061,footprint));
    }
    let frost_lines=pow(abs(streak*1.9),4.)*(1.-smoothstep(0.02,0.12,footprint));
    base=mix(base,base*vec3f(0.38,0.44,0.5),pool)+vec3f(0.086,0.099,0.11)*ice*frost_lines;
    let film=max(ice,damp*mix(0.34,1.,thaw)*(1.-snow)*(0.23+0.77*puddles+rut*0.12));
    let smooth_relief=mix(relief*(1.-0.81*ice),relief*0.055+ripple,pool);
    return RoadMaterial(base,clamp(mix(rough,0.115,pool),0.1,0.98),smooth_relief,film);
}
