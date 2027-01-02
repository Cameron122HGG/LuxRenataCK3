// The map is one picture of county numbers, uploaded once. A date, a colour mode or a moved border changes only the small
// table of colours, so the graphics card repaints nine thousand by four thousand six hundred points without new data.
struct View { origin: vec2f, span: vec2f, size: vec2f, points: vec2f, selected: u32, hover: u32, flags: u32, pad: u32 }
struct Land { color: u32, group: u32 }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var counties: texture_2d<u32>;
@group(0) @binding(2) var<storage, read> land: array<Land>;

struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f }

@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return V(vec4f(p * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), p);
}

fn at(p: vec2f) -> u32 {
  if (any(p < vec2f(0.0)) || any(p >= view.size)) { return 0u; }
  return textureLoad(counties, vec2i(p), 0).r;
}
fn slot(v: u32) -> u32 { return select(v, arrayLength(&land) - 1u, v == 65535u); }

fn shade(p: vec2f, d: vec2f) -> vec3f {
  let v = at(p);
  let water = vec3f(0.075, 0.11, 0.15);
  let s = slot(v);
  let l = land[s];
  var c = select(unpack4x8unorm(l.color).rgb, water, v == 0u);
  let n = array<u32, 4>(at(p + vec2f(d.x, 0.0)), at(p - vec2f(d.x, 0.0)), at(p + vec2f(0.0, d.y)), at(p - vec2f(0.0, d.y)));
  var edge = 0.0;
  for (var i = 0; i < 4; i++) {
    if (n[i] == v) { continue; }
    if (v == 0u || n[i] == 0u) { edge = max(edge, 0.45); }
    else if (land[slot(n[i])].group != l.group) { edge = max(edge, 0.8); }
    else if ((view.flags & 1u) != 0u) { edge = max(edge, 0.22); }
  }
  if (v != 0u && (v == view.selected || v == view.hover)) { c = mix(c, vec3f(1.0), select(0.14, 0.38, v == view.selected)); }
  return mix(c, vec3f(0.02, 0.025, 0.03), edge);
}

@fragment fn fs(in: V) -> @location(0) vec4f {
  let step = view.span / view.points;             // map points for one screen point
  let p = view.origin + in.uv * view.span;
  let d = max(step * 0.9, vec2f(0.5));
  // far out, one screen point covers several counties: take nine samples of it
  var c = vec3f(0.0);
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { c += shade(p + vec2f(f32(x), f32(y)) * step / 3.0, d); } }
  c /= 9.0;
  if ((view.flags & 2u) != 0u) { c = pow(c, vec3f(2.2)); }
  return vec4f(c, 1.0);
}
