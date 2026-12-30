// LuxLauncher Ray Tracing: blocks as light finds them, and water.
override reflections: f32 = 1.0;
override relief_depth: f32 = 1.0;

// How still water leans at `at`, a place in the world.
fn waves(at: vec2<f32>) -> vec2<f32> {
    let t = frame.time;
    let p = vec3<f32>(at * 0.42 + vec2<f32>(t * 0.16, t * 0.10), t * 0.3);
    let q = vec3<f32>(at.yx * 1.1 - vec2<f32>(t * 0.21, t * 0.14), t * 0.4 + 9.0);
    return vec2<f32>(puffs(p) - puffs(p + vec3<f32>(0.24, 0.0, 0.0)), puffs(p) - puffs(p + vec3<f32>(0.0, 0.24, 0.0))) * 0.05
        + (vec2<f32>(puffs(q), puffs(q + 31.0)) - 0.5) * 0.012;
}

struct Look {
    color: vec3<f32>,
    alpha: f32,
    away: vec3<f32>,
    part: f32,
}

// Water without its reflection: clear, and deeper blue the more there is of it.
fn water(input: MaterialInput) -> Look {
    let view = normalize(input.position);
    let distance = length(input.position);
    let level = abs(input.normal.y) > 0.95;
    var lean = vec2<f32>(0.0);
    var normal = input.normal;
    if level {
        lean = waves(input.position.xz + fract(frame.camera_position.xz / 256.0) * 256.0) / (1.0 + distance * 0.02);
        normal = normalize(vec3<f32>(lean.x, sign(input.normal.y), lean.y));
    }
    let around = plain_light(vec3<f32>(0.0, 1.0, 0.0), input.light);
    // What is behind it, bent by the waves.
    let size = vec2<i32>(textureDimensions(opaque_depth));
    var uv = input.screen;
    let bent = uv + lean * 0.35 / (1.0 + distance * 0.12);
    let bent_depth = textureLoad(opaque_depth, clamp(vec2<i32>(bent * vec2<f32>(size)), vec2<i32>(0), size - 1), 0);
    if length(place_of(bent, bent_depth)) > distance {
        uv = bent;
    }
    let texel = clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - 1);
    let depth = textureLoad(opaque_depth, texel, 0);
    let behind = textureLoad(opaque_color, texel, 0).rgb;
    var thick = 80.0;
    if depth > 0.0 {
        thick = min(length(place_of(uv, depth) - input.position), 80.0);
    }
    if frame.eye_in == 1u {
        // From below, the sky shows straight up, and the bottom again along the surface.
        let up = smoothstep(0.55, 0.75, abs(view.y));
        let deep = vec3<f32>(0.012, 0.10, 0.15) * dot(around, frame.luminance);
        set_surface(normal, 0.0, -up);
        return Look(mix(deep, behind, up), 1.0, view, 0.0);
    }
    let tint = input.shaded_tint.rgb / max(max(input.shaded_tint.r, max(input.shaded_tint.g, input.shaded_tint.b)), 0.01);
    let left = exp(-thick * vec3<f32>(0.30, 0.085, 0.055));
    let own = mix(vec3<f32>(0.010, 0.10, 0.145), tint * vec3<f32>(0.03, 0.10, 0.16), 0.35) * around;
    let along = 1.0 - clamp(-dot(view, normal), 0.0, 1.0);
    let part = clamp((0.07 + 0.93 * pow(along, 3.6)) * reflections, 0.0, 1.0);
    var away = reflect(view, normal);
    if level && away.y < 0.012 {
        away = normalize(vec3<f32>(away.x, 0.012, away.z));
    }
    // How much of what is behind shows, for the light that is traced there later. Below nothing says that it is water.
    set_surface(normal, 0.0, -left.g * (1.0 - part));
    return Look(behind * left + own * (1.0 - exp(-thick * 0.16)), 1.0, away, part);
}

// Glass and ice without their reflection.
fn glass(input: MaterialInput) -> Look {
    let view = normalize(input.position);
    // Each texel throws light back its own way, on ice more than on a pane.
    let detail = normalize(mix(input.normal, relief(input).detail, select(0.25, 0.45, (input.tags & ICE) != 0u)));
    let along = 1.0 - clamp(abs(dot(view, detail)), 0.0, 1.0);
    var alpha = input.albedo.a;
    var paint = base_color(input.albedo.rgb, input.shaded_tint.rgb, input.normal, input.emission);
    var part = 0.0;
    if (input.tags & (CLEAR | STAINED | ICE)) != 0u {
        part = (0.05 + 0.95 * pow(along, 4.0)) * reflections;
    }
    if (input.tags & CLEAR) != 0u {
        alpha = 0.0;
    } else if (input.tags & STAINED) != 0u {
        // Deep and even, without the drawing of a pane.
        let gray = dot(paint, frame.luminance);
        paint = max(mix(vec3<f32>(gray), paint, 1.35), vec3<f32>(0.0));
        alpha = 0.46;
    }
    let light = plain_light(input.normal, input.light) + own_glow(input.albedo.rgb, input.emission, input.tags);
    set_surface(input.normal, 0.0, (1.0 - alpha) * (1.0 - part));
    var away = reflect(view, detail);
    away = normalize(away + input.normal * max(0.02 - dot(away, input.normal), 0.0));
    return Look(paint * light, alpha, away, clamp(part, 0.0, 1.0));
}

// How high a texel stands: what is painted dark lies deep.
fn height_at(uv: vec2<f32>, own: f32) -> f32 {
    let paint = block_texture_level(fract(uv), 0.0);
    return select(own, sqrt(dot(paint.rgb, frame.luminance)), paint.a > 0.5);
}

struct Relief {
    detail: vec3<f32>,
    open: f32,
    height: f32,
    level: f32,
}

// The relief of a block, from its own texture whatever it is: each of its 16 by 16 texels leans by those beside it, and
// has edges where they are lower or higher.
fn relief(input: MaterialInput) -> Relief {
    let size = block_texture_size();
    let lod = block_texture_lod();
    let near = (1.0 - smoothstep(0.3, 1.8, lod)) * relief_depth;
    let own = sqrt(dot(input.albedo.rgb, frame.luminance));
    if near <= 0.0 || input.fluid != 0u {
        return Relief(input.normal, 1.0, own, own);
    }
    let across_uv = cross(input.normal, input.tangent.xyz) * input.tangent.w;
    let one = 1.0 / size;
    let at = (floor(input.uv * size) + 0.5) * one;
    let here = height_at(at, own);
    let left = height_at(at - vec2<f32>(one.x, 0.0), here);
    let right = height_at(at + vec2<f32>(one.x, 0.0), here);
    let above = height_at(at - vec2<f32>(0.0, one.y), here);
    let below = height_at(at + vec2<f32>(0.0, one.y), here);
    let level = (left + right + above + below + here) * 0.2;
    let inside = fract(input.uv * size) - 0.5;
    let toward = select(vec2<f32>(-1.0), vec2<f32>(1.0), inside > vec2<f32>(0.0));
    let beside = select(vec2<f32>(left, above), vec2<f32>(right, below), inside > vec2<f32>(0.0));
    let edge = smoothstep(vec2<f32>(0.22), vec2<f32>(0.42), abs(inside)) * (1.0 - smoothstep(0.0, 0.8, lod));
    let slope = vec2<f32>(right - left, below - above) * 1.05 + (beside - here) * toward * edge * 3.0;
    var lean = -slope * near;
    let open = 1.0 - clamp((level - here) * 2.2, 0.0, 0.45) * near;
    let long = length(lean);
    lean *= min(long, 0.62) / max(long, 0.0001);
    let detail = input.normal * sqrt(1.0 - dot(lean, lean)) + input.tangent.xyz * lean.x + across_uv * lean.y;
    return Relief(normalize(detail), open, here, level);
}

fn material(input: MaterialInput) -> Surface {
    if input.fluid != 1u && !input.translucent {
        let base = base_color(input.albedo.rgb, input.shaded_tint.rgb, input.normal, input.emission);
        let glow = own_glow(input.albedo.rgb, input.emission, input.tags);
        let form = relief(input);
        var detail = form.detail;
        // What stands out is worn smooth and what lies deep is rough.
        let worn = clamp((form.height - form.level) * 1.5, -0.25, 0.25);
        // Metal and polished stone reflect, and so does what the rain made wet. The rest shines a little in the sun.
        var gloss = 0.16 + worn * 0.4;
        var metal = false;
        if (input.tags & MIRROR) != 0u {
            gloss = 1.0;
            metal = true;
            detail = input.normal;
        } else if (input.tags & METAL) != 0u {
            gloss = 0.88 + worn * 0.3;
            metal = true;
            detail = normalize(mix(input.normal, detail, 0.35));
        } else if (input.tags & TRIM) != 0u {
            gloss = 0.66 + worn * 0.4;
            metal = true;
        } else if (input.tags & (POLISHED | ICE)) != 0u {
            gloss = 0.7 + worn * 0.4;
            detail = normalize(mix(input.normal, detail, 0.3));
        } else if (input.tags & ORE) != 0u {
            // The gems and not the stone around them: what has a colour, and what is as black as coal.
            let most = max(base.r, max(base.g, base.b));
            let least = min(base.r, min(base.g, base.b));
            let gem = max(smoothstep(0.16, 0.38, (most - least) / max(most, 0.02)) * smoothstep(0.02, 0.2, most),
                smoothstep(0.045, 0.025, most));
            gloss = mix(gloss, 0.86, gem);
            metal = gem > 0.5;
        } else if (input.tags & NETHER_ORE) != 0u {
            let gem = smoothstep(0.22, 0.42, min(base.r, base.g));
            gloss = mix(gloss, 0.86, gem);
            metal = gem > 0.5;
        } else if (input.tags & WOOD) != 0u {
            gloss = 0.38 + worn * 0.5;
        }
        if frame.wetness > 0.0 && input.normal.y > 0.9 && input.light.y > 0.9 && frame.precipitation == 1u {
            let place = input.position.xz + fract(frame.camera_position.xz / 256.0) * 256.0;
            let puddle = smoothstep(0.42, 0.62, puffs(vec3<f32>(place * 0.31, 5.0)));
            gloss = max(gloss, frame.wetness * (0.14 + 0.62 * puddle));
            // Water fills what lies deep.
            detail = normalize(mix(detail, input.normal, puddle * frame.wetness));
        }
        set_surface(input.normal, clamp(gloss, 0.0, 1.0) + select(0.0, 2.0, metal), keep_detail(input.normal, detail, glow));
        set_surface_albedo(base, input.light, form.open);
        let lit = base * (plain_light(input.normal, input.light) + glow);
        return Surface(vec4<f32>(through_air(lit, input.position), 1.0));
    }
    var look: Look;
    if input.fluid == 1u {
        look = water(input);
    } else {
        look = glass(input);
    }
    var color = look.color;
    var alpha = look.alpha;
    if look.part > 0.004 {
        // One place for the ray of both, as each place costs time.
        let seen = mirrored(input.position + input.normal * 0.02, look.away, input.light.y);
        var shine = seen.rgb;
        if input.fluid == 1u && seen.a < 0.5 {
            // The path of light under the sun: each little wave throws it back for a moment.
            let distance = length(input.position);
            let near = max(dot(look.away, frame.light_direction), 0.0);
            let place = input.position.xz + fract(frame.camera_position.xz / 256.0) * 256.0;
            let sparks = smoothstep(0.58, 0.86, puffs(vec3<f32>(place * 5.0, frame.time * 2.2))) * exp(-distance * 0.03);
            let path = pow(near, mix(260.0, 70.0, clamp(distance / 70.0, 0.0, 1.0)));
            shine += body_light() * path * (0.35 + sparks * 5.0) * squared(input.light.y);
        }
        let whole = alpha + look.part * (1.0 - alpha);
        color = mix(color * alpha, shine, look.part) / max(whole, 0.001);
        alpha = whole;
    }
    return Surface(vec4<f32>(through_air(color, input.position), alpha));
}
