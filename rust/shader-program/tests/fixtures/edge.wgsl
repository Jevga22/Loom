diagnostic(off, derivative_uniformity);

struct LoomUniforms {
    size: vec2<f32>,
    time: f32,
    scale: f32,
    args: array<vec4<f32>, 8>,
    contentScale: f32,
    sourceScale: f32,
    targetSize: vec2<f32>,
    origin: vec2<f32>,
    lodBias: vec2<f32>,
    density: vec2<f32>,
}

struct LoomInstance {
    uv: vec2<f32>,
    cellUV: vec2<f32>,
    opacity: f32,
    cell: f32,
    index: f32,
    args: vec4<f32>,
    cellRect: vec4<f32>,
    cellBox: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: LoomUniforms;
@group(0) @binding(1) var loom_content: texture_2d<f32>;
@group(0) @binding(2) var loom_first: texture_2d<f32>;
@group(0) @binding(3) var loom_second: texture_2d<f32>;
@group(0) @binding(4) var loom_source: texture_2d<f32>;
@group(0) @binding(5) var loom_sampler0: sampler;
@group(0) @binding(6) var loom_sampler1: sampler;
@group(0) @binding(7) var loom_linear: sampler;

var<private> loom_instance: LoomInstance;

fn loom_pixel(t: texture_2d<f32>, p: vec2<f32>, scale: f32) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(t));
    let px = p * scale;
    let inside = px.x >= 0.0 && px.y >= 0.0 && px.x <= size.x && px.y <= size.y;
    return select(vec4<f32>(0.0), textureSampleLevel(t, loom_linear, px / max(size, vec2<f32>(1.0)), 0.0), inside);
}

fn loom_covered(color: vec4<f32>) -> vec4<f32> {
    let shown = clamp(color, vec4<f32>(0.0), vec4<f32>(1.0));
    return min(shown, vec4<f32>(shown.a));
}

struct LoomVertexOut {
    @builtin(position) position: vec4<f32>,
}

@vertex fn loom_vertex(@builtin(vertex_index) index: u32) -> LoomVertexOut {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    return LoomVertexOut(vec4<f32>(corner * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0));
}
const lg0: f32 = 1e-05f;
var<private> lg1: array<f32, 2> = array<f32, 2>(2.0f, 3.25f);
fn lf0(p0: i32) -> i32 {
    var v0: i32 = p0;
    var v1: bool;
    var v2: array<f32, 3>;
    v1 = true;
    v2[1] = 4.0f;
    v2[clamp(i32(v0), 0i, 2i)] = 5.0f;
    if (v1) {
        return i32();
    }
    return (i32(-2147483648) / v0);
    return i32();
}
@fragment fn loom_fragment(@builtin(position) loom_frag: vec4<f32>) -> @location(0) vec4<f32> {
    let loom_position = (loom_frag.xy - u.origin) / u.density;
    var v0: vec4<f32>;
    var v1: mat2x2<f32>;
    var v2: vec2<i32>;
    v1 = mat2x2<f32>(1.0f, 0.0f, 0.0f, 1.0f);
    {
        let lt1 = vec2<f32>(2.0f, 3.0f);
        v1[0].y = lt1.x;
        v1[0].x = lt1.y;
    }
    v2 = (vec2<i32>(1i, 2i) << (vec2<u32>(vec2<i32>(3i, 4i)) & vec2<u32>(31u)));
    v0.x = radians(degrees(inverseSqrt((sign(((1.5f - 0.5f * floor(1.5f / 0.5f)) - 0.25f * trunc((1.5f - 0.5f * floor(1.5f / 0.5f)) / 0.25f))) * floor(abs(((1.5f - 0.5f * floor(1.5f / 0.5f)) - 0.25f * trunc((1.5f - 0.5f * floor(1.5f / 0.5f)) / 0.25f))) + 0.5f)))));
    v0.y = f32(lf0(i32(-2147483648)));
    v0.z = dpdx(dpdy(u.scale));
    v0.w = textureSampleLevel(loom_first, loom_sampler0, loom_position, 1.0f).x;
    return loom_covered(v0);
    return loom_covered(vec4<f32>());
}
