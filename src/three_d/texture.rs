//! Deterministic procedural texture generation for native 3D materials.
//!
//! Textures are generated once at compile time into linear-light RGBA maps and
//! sampled bilinearly at render time. Noise comes from the `noise` crate
//! (Perlin fBm / ridged fractal / Worley cells).

use noise::core::worley::ReturnType;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin, RidgedMulti, Worley};

use super::types::Texture;

/// Parameters for one procedural texture bake.
#[derive(Debug, Clone)]
pub struct TextureSpec {
    pub pattern: String,
    pub color: [f32; 3],
    pub color2: [f32; 3],
    pub color3: [f32; 3],
    pub spot_color: [f32; 3],
    pub spot_lat: f32,
    pub spot_lon: f32,
    pub spot_radius: f32,
    pub scale: f32,
    pub bands: f32,
    pub turbulence: f32,
    pub seed: u32,
    pub width: u32,
    pub height: u32,
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if (e1 - e0).abs() < 1e-9 {
        return if x < e0 { 0.0 } else { 1.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn scale_color(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

/// Bake a procedural material texture.
pub fn generate_texture(spec: &TextureSpec) -> Texture {
    let w = spec.width.clamp(8, 2048);
    let h = spec.height.clamp(2, 1024);
    match spec.pattern.as_str() {
        "bands" | "gas" | "gas_giant" | "jupiter" | "saturn" => bake_bands(spec, w, h),
        "earth" => bake_earth(spec, w, h),
        "mars" => bake_mars(spec, w, h),
        "rock" | "moon" | "mercury" => bake_rock(spec, w, h),
        "sun" | "star" => bake_sun(spec, w, h),
        "rings" | "ring" => bake_rings(spec, w, h),
        "noise" | "clouds" | "marble" => bake_noise(spec, w, h),
        _ => bake_noise(spec, w, h),
    }
}

/// Direction on the unit sphere for an equirectangular (u, v) texel.
#[inline]
fn dir_from_uv(u: f32, v: f32) -> [f32; 3] {
    let phi = u * std::f32::consts::TAU;
    let theta = v * std::f32::consts::PI;
    let st = theta.sin();
    [st * phi.cos(), theta.cos(), st * phi.sin()]
}

fn fbm3(seed: u32, frequency: f64, octaves: usize, persistence: f64) -> Fbm<Perlin> {
    Fbm::<Perlin>::new(seed)
        .set_octaves(octaves)
        .set_frequency(frequency)
        .set_persistence(persistence)
}

fn bake_noise(spec: &TextureSpec, w: u32, h: u32) -> Texture {
    let freq = spec.scale.max(0.05) as f64;
    let fbm = fbm3(spec.seed, freq, 5, 0.52);
    Texture::from_fn(w, h, |x, y| {
        let u = (x as f32 + 0.5) / w as f32;
        let v = (y as f32 + 0.5) / h as f32;
        let d = dir_from_uv(u, v);
        let n = fbm.get([d[0] as f64, d[1] as f64, d[2] as f64]);
        let t = smoothstep(-0.45, 0.45, n as f32);
        let c = mix(spec.color, spec.color2, t);
        let grain = 0.92 + 0.16 * ((n * 7.3).sin() as f32).abs();
        let c = scale_color(c, grain);
        [c[0], c[1], c[2], 1.0]
    })
}

fn bake_earth(spec: &TextureSpec, w: u32, h: u32) -> Texture {
    let seed = spec.seed;
    let sc = spec.scale.max(0.2);
    let continent = fbm3(seed, 1.55 * sc as f64, 5, 0.52);
    let detail = fbm3(seed.wrapping_add(71), 5.2 * sc as f64, 4, 0.5);
    let cloud = fbm3(seed.wrapping_add(911), 2.6 * sc as f64, 5, 0.55);
    let cloud_warp = fbm3(seed.wrapping_add(313), 1.1 * sc as f64, 3, 0.5);
    let ocean = spec.color;
    let land = spec.color2;
    let ice = spec.color3;
    let desert = [
        (land[0] * 1.45 + 0.06).min(1.0),
        land[1] * 0.92,
        land[2] * 0.72,
    ];
    Texture::from_fn(w, h, |x, y| {
        let u = (x as f32 + 0.5) / w as f32;
        let v = (y as f32 + 0.5) / h as f32;
        let d = dir_from_uv(u, v);
        let p = [d[0] as f64, d[1] as f64, d[2] as f64];
        let c = (continent.get(p) * 0.5 + 0.5) as f32;
        let det = (detail.get(p) * 0.5 + 0.5) as f32;
        let land_mask = smoothstep(0.515, 0.565, c);
        let land_col = mix(land, desert, smoothstep(0.42, 0.7, det) * 0.55);
        let land_col = scale_color(land_col, 0.72 + 0.5 * det);
        // Shallow shelf glow near coastlines.
        let shelf = smoothstep(0.49, 0.53, c) * (1.0 - land_mask);
        let ocean_col = mix(ocean, scale_color(ocean, 1.7), shelf);
        let mut col = mix(ocean_col, land_col, land_mask);
        // Polar ice caps.
        let lat_noise = (detail.get([p[0] * 3.0, p[1] * 3.0, p[2] * 3.0]) * 0.5 + 0.5) as f32;
        let ice_mask = smoothstep(0.82, 0.93, d[1].abs() + 0.05 * (lat_noise - 0.5));
        col = mix(col, ice, ice_mask);
        // Cloud bands with a warped threshold.
        let warp = (cloud_warp.get(p) * 0.5 + 0.5) as f32;
        let w = warp as f64;
        let cl = (cloud.get([p[0] + w * 0.35, p[1] * 1.15, p[2] - w * 0.35]) * 0.5 + 0.5) as f32;
        let cloud_mask = smoothstep(0.55, 0.68, cl) * (0.72 - 0.2 * ice_mask);
        col = mix(col, ice, cloud_mask);
        [col[0], col[1], col[2], 1.0]
    })
}

fn bake_bands(spec: &TextureSpec, w: u32, h: u32) -> Texture {
    let seed = spec.seed;
    let sc = spec.scale.max(0.1);
    let bands = spec.bands.max(1.0);
    let turb = spec.turbulence.max(0.0);
    let broad = fbm3(seed, 1.1 * sc as f64, 4, 0.55);
    let fine = fbm3(seed.wrapping_add(53), 3.4 * sc as f64, 4, 0.5);
    let storm = fbm3(seed.wrapping_add(197), 2.2 * sc as f64, 3, 0.5);
    let c1 = spec.color;
    let c2 = spec.color2;
    let c3 = spec.color3;
    let spot_lat_r = spec.spot_lat.to_radians();
    let spot_lon_r = spec.spot_lon.to_radians();
    let spot_radius_r = spec.spot_radius.to_radians();
    Texture::from_fn(w, h, |x, y| {
        let u = (x as f32 + 0.5) / w as f32;
        let v = (y as f32 + 0.5) / h as f32;
        let d = dir_from_uv(u, v);
        let p = [d[0] as f64, d[1] as f64, d[2] as f64];
        // Streaks stretch along longitude: high frequency in latitude, low in
        // longitude, producing the characteristic shear bands.
        let shear_p = [p[0] * 1.0, p[1] * bands as f64 * 0.22, p[2] * 1.0];
        let n_broad = broad.get(shear_p) as f32;
        let n_fine = fine.get(shear_p) as f32;
        let warp = turb * (n_broad * 0.9 + n_fine * 0.35);
        let lat = d[1];
        let b = (lat * bands * std::f32::consts::PI + warp * 1.8).sin();
        let mut t = smoothstep(-0.65, 0.65, b);
        // Add narrow bright/dark belts.
        let b2 = (lat * bands * 2.35 * std::f32::consts::PI + warp * 2.4 + 0.6).sin();
        t = (t * 0.8 + 0.2 * (b2 * 0.5 + 0.5)).clamp(0.0, 1.0);
        let mut col = mix(c1, c2, t);
        let belts = smoothstep(
            0.55,
            0.9,
            (b2 * 0.5 + 0.5) * (0.55 + 0.45 * (n_fine * 0.5 + 0.5)),
        );
        col = mix(col, c3, belts * 0.42);
        // Fine mottling.
        let mottle = 0.93 + 0.14 * n_fine;
        col = scale_color(col, mottle);
        // Optional oval storm spot (Great Red Spot / Neptune's dark spot).
        if spec.spot_radius > 0.0 {
            let lon = d[2].atan2(d[0]);
            let mut dlon = lon - spot_lon_r;
            dlon = (dlon + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            let dlat = lat.asin() - spot_lat_r;
            let dx = dlon * lat.cos() / (spot_radius_r * 1.55);
            let dy = dlat / (spot_radius_r * 0.78);
            let edge_noise = storm.get(p) as f32 * 0.12;
            let e = dx * dx + dy * dy + edge_noise;
            let spot = 1.0 - smoothstep(0.72, 1.08, e);
            // Lighter collar around the storm.
            let collar = smoothstep(1.35, 0.9, e) * (1.0 - spot);
            col = mix(col, scale_color(spec.spot_color, 1.5), collar * 0.4);
            col = mix(col, spec.spot_color, spot * 0.96);
        }
        [col[0], col[1], col[2], 1.0]
    })
}

fn bake_mars(spec: &TextureSpec, w: u32, h: u32) -> Texture {
    let seed = spec.seed;
    let sc = spec.scale.max(0.2);
    let fbm = fbm3(seed, 2.1 * sc as f64, 5, 0.55);
    let dark = fbm3(seed.wrapping_add(37), 3.6 * sc as f64, 4, 0.5);
    let fine = fbm3(seed.wrapping_add(113), 9.0 * sc as f64, 3, 0.5);
    let craters = Worley::new(seed.wrapping_add(9))
        .set_return_type(ReturnType::Distance)
        .set_frequency(6.0 * sc as f64);
    let base = spec.color;
    let darkc = spec.color2;
    let ice = spec.color3;
    Texture::from_fn(w, h, |x, y| {
        let u = (x as f32 + 0.5) / w as f32;
        let v = (y as f32 + 0.5) / h as f32;
        let d = dir_from_uv(u, v);
        let p = [d[0] as f64, d[1] as f64, d[2] as f64];
        let n = (fbm.get(p) * 0.5 + 0.5) as f32;
        let dk = smoothstep(0.52, 0.68, (dark.get(p) * 0.5 + 0.5) as f32);
        let mut col = mix(base, darkc, dk * 0.72);
        col = scale_color(col, 0.78 + 0.38 * n);
        let g = (fine.get(p) * 0.5 + 0.5) as f32;
        col = scale_color(col, 0.92 + 0.16 * g);
        let cd = craters.get(p) as f32;
        let rim = smoothstep(0.28, 0.36, cd) * (1.0 - smoothstep(0.36, 0.46, cd));
        col = mix(col, scale_color(base, 1.35), rim * 0.35);
        let cap = smoothstep(0.84, 0.93, d[1].abs() + 0.05 * (n - 0.5));
        col = mix(col, ice, cap);
        [col[0], col[1], col[2], 1.0]
    })
}

fn bake_rock(spec: &TextureSpec, w: u32, h: u32) -> Texture {
    let seed = spec.seed;
    let sc = spec.scale.max(0.2);
    let fbm = fbm3(seed, 2.4 * sc as f64, 5, 0.55);
    let fine = fbm3(seed.wrapping_add(29), 7.0 * sc as f64, 4, 0.5);
    let worley = Worley::new(seed.wrapping_add(77))
        .set_return_type(ReturnType::Distance)
        .set_frequency(4.2 * sc as f64);
    let worley_small = Worley::new(seed.wrapping_add(121))
        .set_return_type(ReturnType::Distance)
        .set_frequency(11.0 * sc as f64);
    let base = spec.color;
    let darkc = spec.color2;
    let light = spec.color3;
    Texture::from_fn(w, h, |x, y| {
        let u = (x as f32 + 0.5) / w as f32;
        let v = (y as f32 + 0.5) / h as f32;
        let d = dir_from_uv(u, v);
        let p = [d[0] as f64, d[1] as f64, d[2] as f64];
        let n = (fbm.get(p) * 0.5 + 0.5) as f32;
        let f = (fine.get(p) * 0.5 + 0.5) as f32;
        let mut col = mix(darkc, base, smoothstep(0.25, 0.75, n));
        col = scale_color(col, 0.82 + 0.34 * f);
        // Craters: dark floors with bright rims, two scales.
        for (wfn, weight) in [(&worley, 0.55f32), (&worley_small, 0.3f32)] {
            let dist = wfn.get(p) as f32;
            let floor = 1.0 - smoothstep(0.0, 0.32, dist);
            let rim = smoothstep(0.30, 0.39, dist) * (1.0 - smoothstep(0.39, 0.5, dist));
            col = mix(col, scale_color(darkc, 0.8), floor * weight * 0.6);
            col = mix(col, light, rim * weight * 0.75);
        }
        [col[0], col[1], col[2], 1.0]
    })
}

fn bake_sun(spec: &TextureSpec, w: u32, h: u32) -> Texture {
    let seed = spec.seed;
    let sc = spec.scale.max(0.2);
    let cells = fbm3(seed, 3.2 * sc as f64, 5, 0.58);
    let fine = fbm3(seed.wrapping_add(17), 8.5 * sc as f64, 4, 0.55);
    let ridged = RidgedMulti::<Perlin>::new(seed.wrapping_add(91))
        .set_octaves(4)
        .set_frequency(2.5 * sc as f64);
    let hot = spec.color;
    let deep = spec.color2;
    let bright = spec.color3;
    Texture::from_fn(w, h, |x, y| {
        let u = (x as f32 + 0.5) / w as f32;
        let v = (y as f32 + 0.5) / h as f32;
        let d = dir_from_uv(u, v);
        let p = [d[0] as f64, d[1] as f64, d[2] as f64];
        let c = (cells.get(p) * 0.5 + 0.5) as f32;
        let f = (fine.get(p) * 0.5 + 0.5) as f32;
        let r = (ridged.get(p).abs()) as f32;
        let mut col = mix(deep, hot, smoothstep(0.25, 0.78, c));
        col = mix(col, bright, smoothstep(0.35, 0.95, f) * 0.55);
        col = mix(col, bright, r * 0.35);
        let glow = 0.85 + 0.3 * c;
        col = scale_color(col, glow * (1.0 + 0.25 * f));
        [col[0], col[1], col[2], 1.0]
    })
}

fn bake_rings(spec: &TextureSpec, w: u32, h: u32) -> Texture {
    let seed = spec.seed;
    let sc = spec.scale.max(0.2);
    let fine = Fbm::<Perlin>::new(seed)
        .set_octaves(4)
        .set_frequency(18.0 * sc as f64)
        .set_persistence(0.55);
    let medium = Fbm::<Perlin>::new(seed.wrapping_add(41))
        .set_octaves(3)
        .set_frequency(5.0 * sc as f64)
        .set_persistence(0.5);
    let base = spec.color;
    let sand = spec.color2;
    let bright = spec.color3;
    Texture::from_fn(w, h, |x, _y| {
        let r = (x as f32 + 0.5) / w as f32;
        let p_fine = [r as f64 * 1.7, seed as f64 * 0.013, 0.0];
        let p_med = [r as f64 * 0.9, seed as f64 * 0.031, 0.0];
        let n = (fine.get(p_fine) * 0.5 + 0.5) as f32;
        let m = (medium.get(p_med) * 0.5 + 0.5) as f32;
        // Broad ring structure + fine ringlets.
        let structure = 0.5 + 0.5 * (r * 28.0 * std::f32::consts::PI).sin().abs();
        let mut density = (0.45 + 0.55 * m) * structure * (0.7 + 0.45 * n);
        // Cassini-style division around 55% radius, and edge fades.
        let div = 1.0 - smoothstep(0.0, 0.035, (r - 0.55).abs());
        density *= 1.0 - div * 0.96;
        let inner_gap = 1.0 - smoothstep(0.0, 0.03, (r - 0.19).abs());
        density *= 1.0 - inner_gap * 0.82;
        density *= smoothstep(0.0, 0.06, r) * (1.0 - smoothstep(0.95, 1.0, r));
        let alpha = (density * 0.62 + 0.03).clamp(0.0, 0.9);
        let t = (m * 0.65 + n * 0.35).clamp(0.0, 1.0);
        let mut col = mix(base, sand, t);
        col = mix(col, bright, smoothstep(0.72, 0.98, structure) * 0.55);
        col = scale_color(col, 0.8 + 0.35 * n);
        [col[0], col[1], col[2], alpha]
    })
}
