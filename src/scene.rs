//! The drawn backgrounds. Each is one small SVG whose colors are names, so it follows the theme.
use slint::{Color, Image};
use std::cell::RefCell;

const SCENES: [&str; 3] = [include_str!("../ui/scenes/train.svg"), include_str!("../ui/scenes/lake.svg"), include_str!("../ui/scenes/city.svg")];
const SKY: &str = include_str!("../ui/scenes/sky.svg");
/// Where the eye should land in each scene. The widget shows only the part around it.
const FOCUS: [i32; 3] = [1200, 900, 1266];
const NAMES: [&str; 26] = ["skya", "skyb", "far", "mid", "near", "ground", "tree", "tree2", "a", "a2", "b", "b2", "lit", "dim", "glow", "deck", "train", "stripe", "cap", "water", "wave", "moon", "crater", "cloud", "cloud2", "star"];
/// Purple, teal, red and amber, each dark and then light.
const COLORS: [&str; 8] = [
    "#1a1335 #3d2563 #33275e #3b2a68 #2f2354 #241a42 #1f3a5a #2b4a6e #8a3f7a #35508f #c9527f #5b3a9c #ffd479 #7d6aa8 #ffd47933 #1c1435 #e9e2fb #e0609a #6d5aa3 #1f2c5c #7a58d6 #e8d3dc #cdb3c2 #4a3673 #382a5e #f4dfa0",
    "#cfd4fb #f8d9ec #b9b2ec #a99be4 #947fd6 #7d67c4 #4f8a86 #67a39b #e98bb0 #8fa8ec #d9588c #6f4fc0 #fff1b8 #d6cdf7 #fff1b855 #5a4699 #ffffff #d9588c #ffffff #8fb0ee #ffffff #ffd98a #ffd98a #ffffff #eef0ff #ffffff",
    "#0c2430 #17505a #17464f #1b5257 #15414a #10323a #0f5a4c #1a7060 #2f6fa0 #3b4f94 #e07a5f #26457e #ffd479 #5f9a98 #ffd47933 #0b2028 #e3f5f2 #e07a5f #4d8f92 #0f3a55 #3fb3b0 #dfe6e0 #bcc9c4 #245c66 #1b4a54 #f4dfa0",
    "#bfe6f2 #fbe9cf #9fd3d6 #7fc2c4 #5fabaf #46949a #2f8069 #4b9a80 #7db4dc #9aa5e0 #ef8a6c #2f6f9c #fff1b8 #c4e6e4 #fff1b855 #2a6670 #ffffff #ef8a6c #ffffff #6bb6d8 #ffffff #ffd98a #ffd98a #ffffff #eafaff #ffffff",
    "#2c1220 #6b2a35 #582a3c #692f3b #4b2230 #351824 #5a5a2c #6f6a34 #b8573f #7a3a63 #e39a4b #8a3040 #ffd98a #a8686a #ffd98a33 #28101a #fbe8e0 #e39a4b #a0606a #4a1c38 #d8646a #f0dcc4 #d4b7a0 #7a3a48 #5f2c3c #f6dfa4",
    "#ffd9c4 #ffc2c0 #f2a7a2 #e48f90 #cf7479 #b85c66 #7f8f4c #98a662 #f3a06b #c787b4 #d94f55 #9c3f5a #fff1b8 #f7cbc4 #fff1b855 #7c3a48 #ffffff #d94f55 #ffffff #d98aa6 #ffffff #fff0b0 #fff0b0 #ffffff #fff0ea #ffffff",
    "#1b1a30 #5e3d38 #44384c #5a4248 #42303a #2d2229 #3f5a34 #55703e #b8743a #5a6288 #d9623f #80442f #ffdf8e #a18470 #ffdf8e33 #211820 #faeede #d9623f #a08478 #26304e #dca04e #f6e2bc #d8bf96 #6a4c4c #503c46 #f8e2a8",
    "#cfe3f0 #ffe0a8 #ecc58c #dfae70 #c99457 #b07c42 #6f8f4a #8aa65f #ef9f5c #8fa6c8 #d9623f #9a5a2c #fff6cc #f5dcae #fff6cc55 #75512c #ffffff #d9623f #ffffff #86b4d0 #ffffff #fff3c0 #fff3c0 #ffffff #f4faff #ffffff",
];

#[derive(Clone)]
pub struct Scene { pub ground: Image, pub sky: Image, pub top: Color, pub bottom: Color }

fn paint(svg: &str, colors: &str) -> String {
    let mut out = String::with_capacity(svg.len() + 1024);
    let mut parts = svg.split('@');
    out.push_str(parts.next().unwrap_or(""));
    for p in parts {
        let n = p.find('"').unwrap_or(p.len());
        out.push_str(NAMES.iter().position(|x| *x == &p[..n]).and_then(|i| colors.split(' ').nth(i)).unwrap_or("none"));
        out.push_str(&p[n..]);
    }
    out
}
fn color(hex: &str) -> Color { let n = u32::from_str_radix(&hex[1..7], 16).unwrap_or(0); Color::from_argb_encoded(0xff00_0000 | n) }
fn image(svg: &str) -> Image { Image::load_from_svg_data(svg.as_bytes()).unwrap_or_default() }

/// `n` is 1 for the first scene. The last few are kept, because both windows ask on every redraw.
pub fn scene(n: i32, hue: i32, dark: bool, small: bool) -> Option<Scene> {
    let svg = SCENES.get((n - 1).try_into().unwrap_or(usize::MAX))?;
    let key = (n, hue, dark, small);
    thread_local!(static KEPT: RefCell<Vec<((i32, i32, bool, bool), Scene)>> = const { RefCell::new(vec![]) });
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if let Some(x) = k.iter().find(|x| x.0 == key) { return Some(x.1.clone()); }
        let colors = COLORS[(hue.clamp(0, 3) * 2 + !dark as i32) as usize];
        let mut g = paint(svg, colors);
        if small { g = g.replacen("width=\"2560\" height=\"520\" viewBox=\"0 0 2560 520\"", &format!("width=\"800\" height=\"520\" viewBox=\"{} 0 800 520\"", FOCUS[(n - 1) as usize] - 400), 1); }
        let mut c = colors.split(' ');
        let s = Scene { ground: image(&g), sky: image(&paint(SKY, colors)), top: color(c.next()?), bottom: color(c.next()?) };
        if k.len() >= 2 { k.remove(0); }
        k.push((key, s.clone()));
        Some(s)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn every_color_has_a_name() {
        for c in COLORS {
            assert_eq!(c.split(' ').count(), NAMES.len());
            for s in SCENES.iter().chain([&SKY]) { let p = paint(s, c); assert!(!p.contains('@') && !p.contains("\"none\" opacity") && !p.contains("fill=\"none\"/")); }
        }
    }
    #[test] fn a_scene_loads_and_plain_has_none() {
        for n in 1..=3 { for small in [false, true] { let s = scene(n, 0, true, small).unwrap(); assert_eq!(s.ground.size().width, if small { 800 } else { 2560 }); } }
        assert!(scene(0, 0, true, false).is_none() && scene(4, 0, true, false).is_none());
    }
}
