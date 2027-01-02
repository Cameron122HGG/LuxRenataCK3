//! Picture work for the bookmark maps: reading and writing DDS, scaling, blurring, distances, pieces. Everything is a plain
//! rectangle of numbers, worked on by rows on all cores.
use rayon::prelude::*;
use std::path::Path;

/// A rectangle of values, row by row.
#[derive(Clone, Debug, Default)]
pub struct Grid<T> {
    pub w: usize,
    pub h: usize,
    pub v: Vec<T>,
}

impl<T: Copy + Default + Send + Sync> Grid<T> {
    pub fn new(w: usize, h: usize) -> Self {
        Grid { w, h, v: vec![T::default(); w * h] }
    }
    pub fn map<U: Copy + Default + Send + Sync>(&self, f: impl Fn(T) -> U + Sync) -> Grid<U> {
        Grid { w: self.w, h: self.h, v: self.v.par_iter().map(|x| f(*x)).collect() }
    }
    /// A piece of it; what lies outside takes the default value.
    pub fn cut(&self, x0: i64, y0: i64, w: usize, h: usize) -> Self {
        let mut g = Grid::new(w, h);
        g.v.par_chunks_mut(w.max(1)).enumerate().for_each(|(y, row)| {
            let sy = y as i64 + y0;
            if sy < 0 || sy >= self.h as i64 {
                return;
            }
            let (a, b) = ((-x0).clamp(0, w as i64), (self.w as i64 - x0).clamp(0, w as i64));
            if b > a {
                let s = sy as usize * self.w + (a + x0) as usize;
                row[a as usize..b as usize].copy_from_slice(&self.v[s..s + (b - a) as usize]);
            }
        });
        g
    }
}

pub type Rgb = Grid<[f32; 3]>;
pub type Mask = Grid<bool>;

/// A picture with transparency, as it is written.
pub type Rgba = Grid<[u8; 4]>;

pub fn read_png(p: &Path) -> Result<(usize, usize, usize, Vec<u8>), String> {
    let e = |x: String| format!("{}: {x}", p.display());
    let f = std::fs::File::open(p).map_err(|x| e(x.to_string()))?;
    decode_png(std::io::BufReader::with_capacity(1 << 20, f)).map_err(e)
}

/// Width, height, bytes per point and the points, for 8-bit RGB and RGBA.
pub fn decode_png(r: impl std::io::BufRead + std::io::Seek) -> Result<(usize, usize, usize, Vec<u8>), String> {
    let mut rd = png::Decoder::new(r).read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; rd.output_buffer_size().ok_or("the picture is too large")?];
    let i = rd.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let ch = match (i.color_type, i.bit_depth) {
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        x => return Err(format!("the format is {x:?}; expected 8-bit RGB")),
    };
    Ok((i.width as usize, i.height as usize, ch, buf))
}

pub fn write_png(p: &Path, g: &Rgba) -> Result<(), String> {
    let e = |x: String| format!("{}: {x}", p.display());
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|x| e(x.to_string()))?;
    }
    let f = std::io::BufWriter::new(std::fs::File::create(p).map_err(|x| e(x.to_string()))?);
    let mut w = png::Encoder::new(f, g.w as u32, g.h as u32);
    w.set_color(png::ColorType::Rgba);
    w.set_compression(png::Compression::Fast);
    w.write_header().and_then(|mut w| w.write_image_data(g.v.as_flattened())).map_err(|x| e(x.to_string()))
}

// ---------- DDS

fn c565(c: u16) -> [i32; 3] {
    let (r, g, b) = ((c >> 11) as i32, (c >> 5 & 63) as i32, (c & 31) as i32);
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
}
fn to565(c: [f32; 3]) -> u16 {
    let q = |v: f32, m: f32| (v.clamp(0., 255.) * m / 255.).round() as u16;
    q(c[0], 31.) << 11 | q(c[1], 63.) << 5 | q(c[2], 31.)
}
fn palette(a: u16, b: u16, four: bool) -> [[i32; 3]; 4] {
    let (p, q) = (c565(a), c565(b));
    let mix = |m: i32, n: i32, d: i32| std::array::from_fn(|i| (p[i] * m + q[i] * n) / d);
    if four || a > b { [p, q, mix(2, 1, 3), mix(1, 2, 3)] } else { [p, q, mix(1, 1, 2), [0; 3]] }
}
fn alphas(a: u8, b: u8) -> [u8; 8] {
    let (p, q) = (a as u32, b as u32);
    std::array::from_fn(|i| {
        let i = i as u32;
        (match i {
            0 => p,
            1 => q,
            _ if p > q => ((8 - i) * p + (i - 1) * q) / 7,
            6 => 0,
            7 => 255,
            _ => ((6 - i) * p + (i - 1) * q) / 5,
        }) as u8
    })
}

/// Largest level of a DXT1 or DXT5 picture.
pub fn read_dds(p: &Path) -> Result<Rgba, String> {
    let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    decode_dds(&b).map_err(|e| format!("{}: {e}", p.display()))
}
pub fn decode_dds(b: &[u8]) -> Result<Rgba, String> {
    let u = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
    if b.len() < 128 || &b[..4] != b"DDS " {
        return Err("not a DDS picture".into());
    }
    let (h, w) = (u(12), u(16));
    if &b[84..88] == b"DX10" && b.len() > 148 && matches!(u(128), 98 | 99) {
        let across = w.div_ceil(4);
        let data = b.get(148..148 + across * h.div_ceil(4) * 16).ok_or("the picture is cut short")?;
        let mut g: Rgba = Grid::new(w, h);
        g.v.par_chunks_mut(w * 4).zip(data.par_chunks(across * 16)).for_each(|(rows, line)| {
            for (bx, k) in line.chunks_exact(16).enumerate() {
                let mut o = [0u8; 64];
                bcdec_rs::bc7(k, &mut o, 16);
                for i in 0..16 {
                    let (x, y) = (bx * 4 + i % 4, i / 4);
                    if x < w && y * w + x < rows.len() {
                        rows[y * w + x] = o[i * 4..i * 4 + 4].try_into().unwrap();
                    }
                }
            }
        });
        return Ok(g);
    }
    if u(80) & 4 == 0 && u(88) == 32 {
        // plain points; the masks say where each colour stands
        let at = |m: usize| (m as u32).trailing_zeros() as usize / 8;
        let (r, gr, bl, al) = (at(u(92)), at(u(96)), at(u(100)), u(104));
        let data = b.get(128..128 + w * h * 4).ok_or("the picture is cut short")?;
        let v = data.chunks_exact(4).map(|c| [c[r.min(3)], c[gr.min(3)], c[bl.min(3)], if al == 0 { 255 } else { c[at(al).min(3)] }]).collect();
        return Ok(Grid { w, h, v });
    }
    let size = match &b[84..88] {
        b"DXT1" => 8,
        b"DXT5" => 16,
        x => return Err(format!("the format is {}; expected DXT1 or DXT5", String::from_utf8_lossy(x))),
    };
    let across = w.div_ceil(4);
    let data = b.get(128..128 + across * h.div_ceil(4) * size).ok_or("the picture is cut short")?;
    let mut g: Rgba = Grid::new(w, h);
    g.v.par_chunks_mut(w * 4).zip(data.par_chunks(across * size)).for_each(|(rows, line)| {
        for (bx, k) in line.chunks_exact(size).enumerate() {
            let c = &k[size - 8..];
            let (a, z) = (u16::from_le_bytes([c[0], c[1]]), u16::from_le_bytes([c[2], c[3]]));
            let pal = palette(a, z, size == 16);
            let bits = u32::from_le_bytes(c[4..8].try_into().unwrap());
            let (al, ab) = if size == 16 { (alphas(k[0], k[1]), u64::from_le_bytes([k[2], k[3], k[4], k[5], k[6], k[7], 0, 0])) } else { ([255; 8], 0) };
            for i in 0..16 {
                let (x, y) = (bx * 4 + i % 4, i / 4);
                if x < w && y * w + x < rows.len() {
                    let (j, n) = ((bits >> (2 * i) & 3) as usize, pal[(bits >> (2 * i) & 3) as usize]);
                    let clear = size == 8 && a <= z && j == 3;
                    rows[y * w + x] = [n[0] as u8, n[1] as u8, n[2] as u8, if clear { 0 } else { al[(ab >> (3 * i) & 7) as usize] }];
                }
            }
        }
    });
    Ok(g)
}

fn block5(p: &[[u8; 4]; 16]) -> [u8; 16] {
    let mut out = [0u8; 16];
    // transparency: the two ends, and the nearest of eight steps
    let (lo, hi) = p.iter().fold((255, 0), |(l, h), c| (c[3].min(l), c[3].max(h)));
    let al = alphas(hi, lo);
    let mut bits = 0u64;
    if hi != lo {
        for (i, c) in p.iter().enumerate() {
            let j = (0..8).min_by_key(|j| al[*j].abs_diff(c[3])).unwrap();
            bits |= (j as u64) << (3 * i);
        }
    }
    (out[0], out[1]) = (hi, lo);
    out[2..8].copy_from_slice(&bits.to_le_bytes()[..6]);
    // colour: the line the colours lie along, then its ends fitted to them; points nobody sees do not count
    let w: [f32; 16] = std::array::from_fn(|i| if p[i][3] == 0 { 0. } else { 1. + p[i][3] as f32 / 64. });
    let sum: f32 = w.iter().sum();
    if sum > 0. {
        let col: [[f32; 3]; 16] = std::array::from_fn(|i| [p[i][0] as f32, p[i][1] as f32, p[i][2] as f32]);
        let mean: [f32; 3] = std::array::from_fn(|k| (0..16).map(|i| col[i][k] * w[i]).sum::<f32>() / sum);
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let mut ax = [0.577f32; 3];
        for _ in 0..6 {
            let mut n = [0f32; 3];
            for i in 0..16 {
                let d = sub(col[i], mean);
                let t = dot(d, ax) * w[i];
                (0..3).for_each(|k| n[k] += d[k] * t);
            }
            let l = dot(n, n).sqrt();
            if l < 1e-4 {
                break;
            }
            ax = n.map(|x| x / l);
        }
        let (mut t0, mut t1) = (f32::MAX, f32::MIN);
        for i in (0..16).filter(|i| w[*i] > 0.) {
            let t = dot(sub(col[i], mean), ax);
            (t0, t1) = (t0.min(t), t1.max(t));
        }
        let mut ends: [[f32; 3]; 2] = [t1, t0].map(|t| std::array::from_fn(|k| mean[k] + ax[k] * t));
        let mut best = (f32::MAX, [0u8; 8]);
        for _ in 0..3 {
            let (mut a, mut b) = (to565(ends[0]), to565(ends[1]));
            if a < b {
                std::mem::swap(&mut a, &mut b);
                ends.swap(0, 1);
            }
            let pal = palette(a, b, true);
            let (mut err, mut bits) = (0f32, 0u32);
            let mut idx = [0usize; 16];
            for i in 0..16 {
                let d = |j: usize| (0..3).map(|k| (pal[j][k] as f32 - col[i][k]).powi(2)).sum::<f32>();
                let j = (0..4).min_by(|x, y| d(*x).total_cmp(&d(*y))).unwrap();
                err += d(j) * w[i];
                idx[i] = j;
                bits |= (j as u32) << (2 * i);
            }
            if err < best.0 {
                best.0 = err;
                best.1[..2].copy_from_slice(&a.to_le_bytes());
                best.1[2..4].copy_from_slice(&b.to_le_bytes());
                best.1[4..].copy_from_slice(&bits.to_le_bytes());
            } else {
                break;
            }
            // with the steps chosen, the best ends by least squares
            let (mut aa, mut bb, mut ab, mut ac, mut bc) = (0f32, 0f32, 0f32, [0f32; 3], [0f32; 3]);
            for i in 0..16 {
                let s = [1., 0., 2. / 3., 1. / 3.][idx[i]];
                let (s, t) = (s, 1. - s);
                aa += s * s * w[i];
                bb += t * t * w[i];
                ab += s * t * w[i];
                for k in 0..3 {
                    ac[k] += s * col[i][k] * w[i];
                    bc[k] += t * col[i][k] * w[i];
                }
            }
            let det = aa * bb - ab * ab;
            if det.abs() < 1e-3 {
                break;
            }
            ends = [std::array::from_fn(|k| (ac[k] * bb - bc[k] * ab) / det), std::array::from_fn(|k| (bc[k] * aa - ac[k] * ab) / det)];
        }
        out[8..].copy_from_slice(&best.1);
    }
    out
}

/// DXT5 without smaller levels, the form the bookmark pictures have.
pub fn encode_dds(g: &Rgba) -> Vec<u8> {
    let (bw, bh) = (g.w.div_ceil(4), g.h.div_ceil(4));
    let mut o = vec![0u8; 128 + bw * bh * 16];
    o[..4].copy_from_slice(b"DDS ");
    let mut put = |i: usize, v: u32| o[i..i + 4].copy_from_slice(&v.to_le_bytes());
    put(4, 124);
    put(8, 0x81007);
    put(12, g.h as u32);
    put(16, g.w as u32);
    put(20, (bw * bh * 16) as u32);
    put(76, 32);
    put(80, 4);
    put(84, u32::from_le_bytes(*b"DXT5"));
    put(108, 0x1000);
    o[128..].par_chunks_mut(bw * 16).enumerate().for_each(|(by, line)| {
        for (bx, k) in line.chunks_exact_mut(16).enumerate() {
            let p = std::array::from_fn(|i| g.v[(by * 4 + i / 4).min(g.h - 1) * g.w + (bx * 4 + i % 4).min(g.w - 1)]);
            k.copy_from_slice(&block5(&p));
        }
    });
    o
}

// ---------- filters

/// Blur, edges mirrored.
pub fn blur<const N: usize>(g: &Grid<[f32; N]>, sigma: f32) -> Grid<[f32; N]>
where
    [f32; N]: Default,
{
    let r = (4. * sigma + 0.5) as i64;
    let k: Vec<f32> = (-r..=r).map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp()).collect();
    let s: f32 = k.iter().sum();
    let k: Vec<f32> = k.iter().map(|x| x / s).collect();
    let side = |i: i64, n: usize| {
        let (n, m) = (n as i64, 2 * n as i64);
        let i = i.rem_euclid(m);
        (if i < n { i } else { m - 1 - i }) as usize
    };
    let mut a: Grid<[f32; N]> = Grid::new(g.w, g.h);
    a.v.par_chunks_mut(g.w).zip(g.v.par_chunks(g.w)).for_each(|(o, row)| {
        let wide: Vec<[f32; N]> = (-r..g.w as i64 + r).map(|x| row[side(x, g.w)]).collect();
        for (x, o) in o.iter_mut().enumerate() {
            let mut t = [0f32; N];
            for (c, f) in wide[x..x + k.len()].iter().zip(&k) {
                for n in 0..N {
                    t[n] += c[n] * f;
                }
            }
            *o = t;
        }
    });
    let mut b: Grid<[f32; N]> = Grid::new(g.w, g.h);
    b.v.par_chunks_mut(g.w).enumerate().for_each(|(y, o)| {
        for (i, f) in k.iter().enumerate() {
            let s = side(y as i64 + i as i64 - r, g.h) * g.w;
            for (o, c) in o.iter_mut().zip(&a.v[s..s + g.w]) {
                for n in 0..N {
                    o[n] += c[n] * f;
                }
            }
        }
    });
    b
}
pub fn blur_mask(m: &Mask, sigma: f32) -> Grid<[f32; 1]> {
    blur(&m.map(|b| [b as u8 as f32]), sigma)
}

/// The picture seen through a window: point (x, y) of the result is taken at (x0 + (x+.5)*step, y0 + (y+.5)*step).
pub fn view<const N: usize>(g: &Grid<[f32; N]>, x0: f64, y0: f64, step: f64, w: usize, h: usize) -> Grid<[f32; N]>
where
    [f32; N]: Default,
{
    let cubic = |v: [f32; 4], d: f32| {
        let (a, b, c, e) = (v[1], v[2] - v[0], 2. * (v[0] - v[1]) + v[2] - v[3], v[1] - v[0] - v[2] + v[3]);
        a + d * (b + d * (c + d * e))
    };
    let mut o: Grid<[f32; N]> = Grid::new(w, h);
    o.v.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let sy = y0 + (y as f64 + 0.5) * step;
        if sy < 0. || sy >= g.h as f64 {
            return;
        }
        let (fy, ry) = ((sy - 0.5).floor(), (sy - 0.5 - (sy - 0.5).floor()) as f32);
        let ys: [usize; 4] = std::array::from_fn(|i| (fy as i64 + i as i64 - 1).clamp(0, g.h as i64 - 1) as usize * g.w);
        for (x, p) in row.iter_mut().enumerate() {
            let sx = x0 + (x as f64 + 0.5) * step;
            if sx < 0. || sx >= g.w as f64 {
                continue;
            }
            let (fx, rx) = ((sx - 0.5).floor(), (sx - 0.5 - (sx - 0.5).floor()) as f32);
            let xs: [usize; 4] = std::array::from_fn(|i| (fx as i64 + i as i64 - 1).clamp(0, g.w as i64 - 1) as usize);
            for n in 0..N {
                p[n] = cubic(ys.map(|s| cubic(xs.map(|t| g.v[s + t][n]), rx)), ry);
            }
        }
    });
    o
}

/// Resizes with a Lanczos window of three.
pub fn resize(g: &Rgb, w: usize, h: usize) -> Rgb {
    resize_from(g, [0., 0., g.w as f64, g.h as f64], w, h)
}

/// The same for a piece of the picture: left, top, right and bottom in its points, parts of points too.
pub fn resize_from(g: &Rgb, piece: [f64; 4], w: usize, h: usize) -> Rgb {
    fn weights(start: f64, long: f64, from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
        let k = long / to as f64;
        let f = k.max(1.);
        let sinc = |x: f64| if x == 0. { 1. } else { (x * std::f64::consts::PI).sin() / (x * std::f64::consts::PI) };
        (0..to)
            .map(|i| {
                let c = start + (i as f64 + 0.5) * k;
                let (a, b) = (((c - 3. * f + 0.5).max(0.)) as usize, ((c + 3. * f + 0.5) as usize).min(from));
                let v: Vec<f64> = (a..b).map(|x| (x as f64 + 0.5 - c) / f).map(|x| if x.abs() < 3. { sinc(x) * sinc(x / 3.) } else { 0. }).collect();
                let s: f64 = v.iter().sum();
                (a, v.iter().map(|x| (x / s) as f32).collect())
            })
            .collect()
    }
    let (wx, wy) = (weights(piece[0], piece[2] - piece[0], g.w, w), weights(piece[1], piece[3] - piece[1], g.h, h));
    let mut a: Rgb = Grid::new(w, g.h);
    a.v.par_chunks_mut(w).zip(g.v.par_chunks(g.w)).for_each(|(o, row)| {
        for (o, (s, k)) in o.iter_mut().zip(&wx) {
            for (c, f) in row[*s..].iter().zip(k) {
                (0..3).for_each(|n| o[n] += c[n] * f);
            }
        }
    });
    let mut b: Rgb = Grid::new(w, h);
    b.v.par_chunks_mut(w).zip(&wy).for_each(|(o, (s, k))| {
        for (i, f) in k.iter().enumerate() {
            for (o, c) in o.iter_mut().zip(&a.v[(s + i) * w..]) {
                (0..3).for_each(|n| o[n] += c[n] * f);
            }
        }
    });
    b
}

/// One step of growing by the four neighbours; `all` also by the corners. With `out` as what lies beyond the edge.
fn step(m: &Mask, all: bool, grow: bool, out: bool) -> Mask {
    let mut o: Mask = Grid::new(m.w, m.h);
    let at = |x: i64, y: i64| if x < 0 || y < 0 || x >= m.w as i64 || y >= m.h as i64 { out } else { m.v[y as usize * m.w + x as usize] };
    let (w, h) = (m.w, m.h);
    o.v.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let inner = y > 0 && y + 1 < h;
        for (x, p) in row.iter_mut().enumerate() {
            let i = y * w + x;
            let near = if inner && x > 0 && x + 1 < w {
                let v = &m.v;
                let c = [v[i - 1], v[i + 1], v[i - w], v[i + w]];
                let d = [v[i - w - 1], v[i - w + 1], v[i + w - 1], v[i + w + 1]];
                if grow { c.contains(&true) || (all && d.contains(&true)) } else { !c.contains(&false) && (!all || !d.contains(&false)) }
            } else {
                let (x, y) = (x as i64, y as i64);
                let c = [at(x - 1, y), at(x + 1, y), at(x, y - 1), at(x, y + 1)];
                let d = [at(x - 1, y - 1), at(x + 1, y - 1), at(x - 1, y + 1), at(x + 1, y + 1)];
                if grow { c.contains(&true) || (all && d.contains(&true)) } else { !c.contains(&false) && (!all || !d.contains(&false)) }
            };
            *p = if grow { m.v[i] || near } else { m.v[i] && near };
        }
    });
    o
}
pub fn grow(m: &Mask, n: usize) -> Mask {
    (0..n).fold(m.clone(), |m, _| step(&m, false, true, false))
}
pub fn grow_round(m: &Mask) -> Mask {
    step(m, true, true, false)
}
pub fn shrink(m: &Mask, n: usize) -> Mask {
    (0..n).fold(m.clone(), |m, _| step(&m, false, false, false))
}
pub fn either(a: &Mask, b: &Mask) -> Mask {
    Grid { w: a.w, h: a.h, v: a.v.iter().zip(&b.v).map(|(x, y)| *x || *y).collect() }
}
pub fn without(a: &Mask, b: &Mask) -> Mask {
    Grid { w: a.w, h: a.h, v: a.v.iter().zip(&b.v).map(|(x, y)| *x && !*y).collect() }
}

/// Distance from every point that is set to the nearest that is not.
pub fn distance(m: &Mask) -> Grid<f32> {
    const FAR: f32 = 1e9;
    let (w, h) = (m.w, m.h);
    // down the columns first: plain counting, kept by rows for the cache
    let mut d: Vec<f32> = m.v.iter().map(|b| if *b { FAR } else { 0. }).collect();
    for y in 1..h {
        let (a, b) = d.split_at_mut(y * w);
        a[(y - 1) * w..].iter().zip(&mut b[..w]).for_each(|(p, q)| *q = q.min(p + 1.));
    }
    for y in (0..h.saturating_sub(1)).rev() {
        let (a, b) = d.split_at_mut((y + 1) * w);
        b[..w].iter().zip(&mut a[y * w..]).for_each(|(p, q)| *q = q.min(p + 1.));
    }
    // then along the rows the lowest of all parabolas
    d.par_chunks_mut(w).for_each(|row| {
        let f: Vec<f64> = row.iter().map(|x| if *x >= FAR { 1e12 } else { (*x as f64).powi(2) }).collect();
        let (mut v, mut z) = (vec![0usize; w], vec![0f64; w + 1]);
        let mut k = 0;
        (z[0], z[1]) = (f64::MIN, f64::MAX);
        for q in 1..w {
            loop {
                let p = v[k];
                let s = ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2 * q - 2 * p) as f64;
                if s <= z[k] && k > 0 {
                    k -= 1;
                    continue;
                }
                if s <= z[k] {
                    v[0] = q;
                    z[1] = f64::MAX;
                } else {
                    k += 1;
                    v[k] = q;
                    z[k] = s;
                    z[k + 1] = f64::MAX;
                }
                break;
            }
        }
        k = 0;
        for (q, o) in row.iter_mut().enumerate() {
            while z[k + 1] < q as f64 {
                k += 1;
            }
            *o = (((q as f64 - v[k] as f64).powi(2) + f[v[k]]).sqrt() as f32).min(1e6);
        }
    });
    Grid { w, h, v: d }
}

/// Numbers the pieces of a mask (touching by an edge), from 1; and how large each is, from index 1.
pub fn pieces(m: &Mask) -> (Vec<u32>, Vec<u32>) {
    let (mut id, mut size) = (vec![0u32; m.v.len()], vec![0u32]);
    let mut todo = Vec::new();
    for s in 0..m.v.len() {
        if !m.v[s] || id[s] != 0 {
            continue;
        }
        let n = size.len() as u32;
        size.push(0);
        id[s] = n;
        todo.push(s);
        while let Some(i) = todo.pop() {
            size[n as usize] += 1;
            let x = i % m.w;
            for j in [(x > 0).then(|| i - 1), (x + 1 < m.w).then(|| i + 1), (i >= m.w).then(|| i - m.w), (i + m.w < m.v.len()).then(|| i + m.w)].into_iter().flatten() {
                if m.v[j] && id[j] == 0 {
                    id[j] = n;
                    todo.push(j);
                }
            }
        }
    }
    (id, size)
}

/// Value of a bent line at x.
pub fn ramp(x: f32, xs: &[f32], ys: &[f32]) -> f32 {
    if x <= xs[0] {
        return ys[0];
    }
    for i in 1..xs.len() {
        if x <= xs[i] {
            return ys[i - 1] + (ys[i] - ys[i - 1]) * (x - xs[i - 1]) / (xs[i] - xs[i - 1]);
        }
    }
    ys[ys.len() - 1]
}

/// The same numbers every time, so one map drawn twice is one map.
pub struct Dice(pub u64);
impl Dice {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ z >> 31
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn unit(&mut self) -> f32 {
        ((self.next() >> 40) as f32 + 0.5) / (1u64 << 24) as f32
    }
    /// Grain: every point a number around 0 with the spread 1.
    pub fn grain(seed: u64, w: usize, h: usize) -> Grid<[f32; 1]> {
        let mut g: Grid<[f32; 1]> = Grid::new(w, h);
        g.v.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let mut d = Dice(seed << 32 ^ (y as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93));
            row.iter_mut().for_each(|p| *p = [(-2. * d.unit().ln()).sqrt() * (std::f32::consts::TAU * d.unit()).cos()]);
        });
        g
    }
}

pub fn over(below: [u8; 4], c: [f32; 3], a: f32) -> [u8; 4] {
    let (a, b) = (a.clamp(0., 1.), below[3] as f32 / 255.);
    let o = a + b * (1. - a);
    if o <= 0. {
        return [0; 4];
    }
    let m = |i: usize| ((c[i] * a + below[i] as f32 * b * (1. - a)) / o).clamp(0., 255.).round() as u8;
    [m(0), m(1), m(2), (o * 255.).round() as u8]
}

/// Lays one picture on another with its upper left corner at (x, y).
pub fn lay(on: &mut Rgba, p: &Rgba, x: i64, y: i64) {
    for j in 0..p.h as i64 {
        for i in 0..p.w as i64 {
            let (a, b) = (x + i, y + j);
            let c = p.v[j as usize * p.w + i as usize];
            if c[3] > 0 && a >= 0 && b >= 0 && a < on.w as i64 && b < on.h as i64 {
                let q = &mut on.v[b as usize * on.w + a as usize];
                *q = over(*q, [c[0] as f32, c[1] as f32, c[2] as f32], c[3] as f32 / 255.);
            }
        }
    }
}

/// Shapes for the small marks, drawn with soft edges.
pub enum Shape<'a> {
    Poly(&'a [(f32, f32)]),
    Line(&'a [(f32, f32)], f32),
    Rect(f32, f32, f32, f32),
    Oval(f32, f32, f32, f32),
}
impl Shape<'_> {
    fn holds(&self, x: f32, y: f32) -> bool {
        match self {
            Shape::Rect(a, b, c, d) => x >= *a && x <= *c && y >= *b && y <= *d,
            Shape::Oval(a, b, c, d) => (((x - (a + c) / 2.) / ((c - a) / 2.)).powi(2) + ((y - (b + d) / 2.) / ((d - b) / 2.)).powi(2)) <= 1.,
            Shape::Poly(p) => (0..p.len()).filter(|i| {
                let (a, b) = (p[*i], p[(i + 1) % p.len()]);
                (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0
            }).count() % 2 == 1,
            Shape::Line(p, w) => p.windows(2).any(|s| {
                let ((ax, ay), (bx, by)) = (s[0], s[1]);
                let (dx, dy) = (bx - ax, by - ay);
                let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
                (x - ax - t * dx).powi(2) + (y - ay - t * dy).powi(2) <= (w / 2.).powi(2)
            }),
        }
    }
    pub fn draw(&self, on: &mut Rgba, c: [f32; 4], zoom: f32) {
        let (w, h) = (on.w, on.h);
        let pts: Vec<(f32, f32)> = match self {
            Shape::Poly(p) | Shape::Line(p, _) => p.to_vec(),
            Shape::Rect(a, b, c, d) | Shape::Oval(a, b, c, d) => vec![(*a, *b), (*c, *d)],
        };
        let lim = |f: fn(&(f32, f32)) -> f32, n: usize| {
            let (a, b) = pts.iter().map(f).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
            (((a * zoom - 8.).max(0.) as usize).min(n), ((b * zoom + 8.).max(0.) as usize).min(n))
        };
        let ((x0, x1), (y0, y1)) = (lim(|p| p.0, w), lim(|p| p.1, h));
        for y in y0..y1 {
            for x in x0..x1 {
                let n = (0..16).filter(|i| self.holds((x as f32 + (i % 4) as f32 / 4. + 0.125) / zoom, (y as f32 + (i / 4) as f32 / 4. + 0.125) / zoom)).count();
                if n > 0 {
                    let q = &mut on.v[y * w + x];
                    *q = over(*q, [c[0], c[1], c[2]], c[3] / 255. * n as f32 / 16.);
                }
            }
        }
    }
}

/// One line of text; `turn` in radians about its point. Letters are set by their own widths, or spread over `spread`.
pub fn letters(on: &mut Rgba, font: &fontdue::Font, text: &str, px: f32, at: impl Fn(usize, f32) -> (f32, f32), turn: f32, c: [f32; 4]) {
    let big = px * 2.;
    let wide: Vec<f32> = text.chars().map(|ch| font.metrics(ch, big).advance_width / 2.).collect();
    let all: f32 = wide.iter().sum();
    let mid = font.horizontal_line_metrics(big).map_or(0., |m| (m.ascent + m.descent) / 2.);
    let mut run = -all / 2.;
    for (i, ch) in text.chars().enumerate() {
        let (cx, cy) = at(i, run + wide[i] / 2.);
        run += wide[i];
        let (m, b) = font.rasterize(ch, big);
        if m.width == 0 {
            continue;
        }
        let (s, k) = turn.sin_cos();
        let r = px as i64 + 2;
        for y in -r..=r {
            for x in -r..=r {
                let (px_, py) = ((cx + x as f32).floor() + 0.5, (cy + y as f32).floor() + 0.5);
                let (dx, dy) = (px_ - cx, py - cy);
                // back into the upright letter, at twice the size
                let (u, v) = (2. * (dx * k + dy * s) + m.advance_width / 2. - m.xmin as f32, 2. * (-dx * s + dy * k) - mid + (m.ymin + m.height as i32) as f32);
                let get = |x: f32, y: f32| if x < 0. || y < 0. || x >= m.width as f32 || y >= m.height as f32 { 0. } else { b[y as usize * m.width + x as usize] as f32 / 255. };
                let a = (get(u - 0.5, v - 0.5) + get(u + 0.5, v - 0.5) + get(u - 0.5, v + 0.5) + get(u + 0.5, v + 0.5)) / 4.;
                if a > 0. && px_ >= 0. && py >= 0. && (px_ as usize) < on.w && (py as usize) < on.h {
                    let q = &mut on.v[py as usize * on.w + px_ as usize];
                    *q = over(*q, [c[0], c[1], c[2]], a * c[3] / 255.);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mask(s: &[&str]) -> Mask {
        Grid { w: s[0].len(), h: s.len(), v: s.iter().flat_map(|l| l.bytes().map(|b| b == b'#')).collect() }
    }
    #[test]
    fn distances() {
        // against the plain way, on a mask of chance
        let mut r = Dice(5);
        let m = Grid { w: 37, h: 23, v: (0..37 * 23).map(|_| r.below(9) != 0).collect() };
        let d = distance(&m);
        for y in 0..23i32 {
            for x in 0..37i32 {
                let want = (0..23).flat_map(|b| (0..37).map(move |a| (a, b))).filter(|(a, b)| !m.v[(b * 37 + a) as usize]).map(|(a, b)| (((a - x).pow(2) + (b - y).pow(2)) as f32).sqrt()).fold(f32::MAX, f32::min);
                assert!((d.v[(y * 37 + x) as usize] - want).abs() < 1e-3);
            }
        }
        assert!(distance(&mask(&["##", "##"])).v.iter().all(|x| *x > 1000.));
    }
    #[test]
    fn shapes() {
        let m = mask(&["#.#..", "###..", "....#"]);
        let (_, s) = pieces(&m);
        assert_eq!(s, [0, 5, 1]);
        assert_eq!(grow(&mask(&["...", ".#.", "..."]), 1).v.iter().filter(|x| **x).count(), 5);
        assert_eq!(shrink(&mask(&["###", "###", "###"]), 1).v.iter().filter(|x| **x).count(), 1);
    }
    #[test]
    fn blur_keeps_flat() {
        let g: Grid<[f32; 1]> = Grid { w: 9, h: 7, v: vec![[3.]; 63] };
        assert!(blur(&g, 4.).v.iter().all(|x| (x[0] - 3.).abs() < 1e-4));
        assert!(view(&g, 0., 0., 0.5, 18, 14).v.iter().all(|x| (x[0] - 3.).abs() < 1e-4));
    }
    #[test]
    fn dds_there_and_back() {
        let mut g: Rgba = Grid::new(64, 32);
        for (i, p) in g.v.iter_mut().enumerate() {
            let (x, y) = (i % 64, i / 64);
            *p = [(x * 4) as u8, (y * 8) as u8, 90, if x < 20 { 0 } else { (x * 4) as u8 }];
        }
        let b = encode_dds(&g);
        assert_eq!(b.len(), 128 + 64 * 32);
        let r = decode_dds(&b).unwrap();
        for (a, b) in g.v.iter().zip(&r.v) {
            assert!(a[3].abs_diff(b[3]) < 4, "{a:?} {b:?}");
            assert!(a[3] == 0 || (0..3).all(|i| a[i].abs_diff(b[i]) < 14), "{a:?} {b:?}");
        }
    }
}
