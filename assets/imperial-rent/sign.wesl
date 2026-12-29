// Φ, the sign of imperial rent: a sheet of light burning behind black iron.
//
// The iron's own circle is every hour worked. The light's area is what the pay is worth, on the same scale, so what
// burns past the iron's circle is the rent. `make_sign.py` in design/bevy-assets/imperial-rent forges the iron.
import bevy_render::globals::Globals;
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(0) @binding(1) var<uniform> globals: Globals;

// x: the light's area against the ring's. y: how brightly it burns. z: the share of the rent lost. w: 1 where it moves.
@group(1) @binding(0) var<uniform> light: vec4<f32>;
@group(1) @binding(1) var iron: texture_2d<f32>;
@group(1) @binding(2) var iron_sampler: sampler;
@group(1) @binding(3) var heat: texture_2d<f32>;
@group(1) @binding(4) var heat_sampler: sampler;
@group(1) @binding(5) var grain: texture_2d<f32>;
@group(1) @binding(6) var grain_sampler: sampler;

const TURN: f32 = 6.2831853;
// The camera of make_sign.py.
const HALF_VIEW: f32 = 2.55;
const DISTANCE: f32 = 9.0;
const YAW: vec2<f32> = vec2<f32>(0.9455186, -0.3255682);
const PITCH: vec2<f32> = vec2<f32>(0.9902681, 0.1391731);
// How far behind the iron the light burns.
const SHEET: f32 = -0.16;

fn turned(ray: vec3<f32>) -> vec3<f32> {
    let x = YAW.x * ray.x + YAW.y * ray.z;
    let z = -YAW.y * ray.x + YAW.x * ray.z;
    return vec3<f32>(x, PITCH.x * ray.y - PITCH.y * z, PITCH.y * ray.y + PITCH.x * z);
}

/// Where a point of the picture looks at the sheet of light.
fn on_the_sheet(uv: vec2<f32>) -> vec2<f32> {
    let eye = turned(vec3<f32>(0.0, 0.0, DISTANCE));
    let across = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0) * HALF_VIEW / DISTANCE;
    let ray = turned(vec3<f32>(across, -1.0));
    return eye.xy + ray.xy * (SHEET - eye.z) / ray.z;
}

fn grains(at: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(grain, grain_sampler, (at.yx + 0.5) / 64.0, 0.0);
}

/// Smoke round the ring: it wraps where the angle does.
fn smoke(turn: f32, r: f32, t: f32, fine: f32) -> f32 {
    let u = turn * 64.0 * fine;
    let v = r * 7.0 * fine;
    return 0.5 * grains(vec2<f32>(u, v - t * 3.0)).x
        + 0.275 * grains(vec2<f32>(u * 2.0 + 7.0, v * 2.0 - t * 5.0)).y
        + 0.15125 * grains(vec2<f32>(u * 4.0 + 14.0, v * 4.0 - t * 7.0)).z
        + 0.0831875 * grains(vec2<f32>(u * 8.0 + 21.0, v * 8.0 - t * 9.0)).w;
}

fn rule(r: f32, at: f32, wide: f32) -> f32 {
    let off = (r - at) / wide;
    return exp(-off * off);
}

/// The marks of the ruled dial, one each `degrees`.
fn marks(turn: f32, r: f32, degrees: f32, long: f32, wide: f32) -> f32 {
    let between = fract(turn * 360.0 / degrees + 0.5) - 0.5;
    let off = abs(between) * degrees / 360.0 * TURN * r;
    let inner = 1.7520508;
    return f32(off < wide && r > inner && r < inner - 0.02 + long);
}

fn linear(shown: vec3<f32>) -> vec3<f32> {
    return select(
        pow((shown + 0.055) / 1.055, vec3<f32>(2.4)),
        shown / 12.92,
        shown <= vec3<f32>(0.04045)
    );
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let edge_at = sqrt(max(light.x, 0.0));
    let bright = light.y;
    let lost = light.z;
    let t = select(1.0, globals.time, light.w > 0.5);
    // One pixel, in the measure of the ring's radius: a line is never drawn finer than it can be shown.
    let pixel = 2.0 * HALF_VIEW / max(in.size.y, 1.0);

    let at = on_the_sheet(in.uv);
    let r = length(at);
    let turn = atan2(at.y, at.x) / TURN;
    let past = max(r - edge_at, 0.0);

    // The light: a disc of fire, its rim, and what licks past it.
    let fire = smoke(turn, r - t * 0.12, t * 0.5, 1.0);
    let sparks = smoke(turn + 0.27, r - t * 0.2, t * 0.8, 2.0);
    let rays = max(smoke(turn, 0.0, t * 0.12, 1.0) - 0.40, 0.0) * 1.6;
    let gutter = max(smoke(t * 1.43, 0.0, t * 3.0, 1.0) - 0.3, 0.0);
    let line = max(0.022, pixel * 0.9);
    let body = (1.0 - smoothstep(edge_at - 0.10, edge_at + 0.02, r)) * (0.35 + 0.9 * fire)
        * (0.55 + 0.45 * smoothstep(0.0, max(edge_at, 0.001), r));
    let tongue = exp(-past / (0.03 + 0.95 * bright * clamp(fire - 0.30, 0.0, 1.0) * (0.45 + sparks)))
        * step(edge_at - 0.01, r);
    let halo = exp(-past * 1.25) * 0.24 * step(edge_at - 0.05, r) * (1.0 + 2.2 * rays);
    let slit = 1.0 - 0.80 * (1.0 - smoothstep(0.10, 0.80, r));
    var burn = (body * slit * 0.9 + tongue * 0.75 + halo) * pow(bright, 0.85)
        + rule(r, edge_at, line) * (0.45 + 0.9 * bright);
    burn = clamp(burn * (1.0 - 0.5 * lost * light.w * gutter), 0.0, 3.0);
    var glow = vec3<f32>(1.25 * pow(burn, 0.80), 0.34 * pow(burn, 1.55), 0.055 * pow(burn, 2.6));

    // The dial behind it: one, two and three hours for an hour worked.
    let ruled = rule(r, 1.0, 0.0055) * 0.4 + (rule(r, 1.4142136, 0.0055) + rule(r, 1.7320508, 0.0055)) * 0.75
        + rule(r, 2.02, 0.004) * 0.35 + marks(turn, r, 5.0, 0.055, 0.0045) * 0.5 + marks(turn, r, 30.0, 0.12, 0.006) * 0.9;
    glow += ruled * (1.0 - smoothstep(0.012, 0.028, pixel)) * vec3<f32>(0.62, 0.20, 0.07) * (0.35 + 0.4 * bright);

    // The iron, which shivers as the rent is lost.
    let shiver = vec2<f32>(sin(t * 41.0), cos(t * 37.0)) * 0.0035 * lost * light.w;
    let struck = textureSample(iron, iron_sampler, in.uv + shiver);
    let told = textureSample(heat, heat_sampler, in.uv + shiver);
    let cold = struck.x * struck.x * 0.25;
    let rim = struck.z * struck.z;
    let reach = exp(-max(told.z * 3.0 - edge_at, 0.0) * 1.6);
    var metal = cold * vec3<f32>(1.05, 0.92, 1.0)
        + struck.y * 1.35 * reach * (1.1 * bright + 0.10) * vec3<f32>(0.62, 0.07, 0.008)
        + rim * reach * (bright * 1.5 + 0.06) * vec3<f32>(1.5, 0.36, 0.06);
    let crack = told.x * told.x * smoothstep(0.0, 0.12, lost * 0.62 - (0.70 - told.y)) * (0.35 + 1.1 * lost);
    let beat = 0.85 + 0.6 * (grains(vec2<f32>(at.x * 3.0 + t * 1.3, at.y * 3.0)).y - 0.5);
    metal += crack * beat * vec3<f32>(1.9, 0.20, 0.012)
        + clamp(crack - 0.9, 0.0, 1.0) * vec3<f32>(0.6, 0.8, 0.35);

    // What the light throws over everything in front of it.
    let near = abs(r - edge_at);
    let thrown = (0.10 + 0.9 * bright) * (0.30 * exp(-near / 0.05) + 0.26 * exp(-near / 0.22) + 0.13 * exp(-past / 0.9))
        + 0.10 * bright * (1.0 - smoothstep(0.0, edge_at + 0.3, r));
    let veil = thrown * vec3<f32>(1.05, 0.25, 0.05);
    glow += veil;
    metal += veil * 0.28;

    // The picture ends in the dark before its square does.
    let out = length(in.uv * 2.0 - 1.0);
    let held = 1.0 - smoothstep(0.62, 0.99, out);
    let solid = struck.w;
    var seen = mix(glow * held, metal, solid) * 1.12;
    seen = seen * (1.0 + seen / 6.0) / (1.0 + seen * 0.55);
    seen = pow(clamp(seen, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 1.62));
    // Light adds to what lies under it, iron covers it, and round both the ground is burnt dark.
    let burnt = 0.90 * (1.0 - smoothstep(0.45, 1.0, out));
    let lit = linear(seen);
    let cover = max(max(solid, burnt), max(lit.r, max(lit.g, lit.b)));
    return vec4<f32>(lit / max(cover, 0.001), cover);
}
