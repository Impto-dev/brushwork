//! How to show a material without the game's own effects.

use crate::{vmt::Material, vtf::Texture, Content};

pub struct Look {
    pub main: Option<Texture>,
    /// Second texture of terrain that blends two.
    pub second: Option<Texture>,
    /// Water and mirrors get their look from what is around them, so they show as one colour.
    pub plain: bool,
    pub color: [f32; 3],
    pub alpha: f32,
    pub translucent: bool,
    pub alpha_test: bool,
    pub two_sided: bool,
}

fn texture(content: &Content, m: &Material, key: &str, largest: usize) -> Option<Texture> {
    let name = m.get(key)?;
    let name = name.strip_suffix(".vtf").unwrap_or(name);
    let data = content.read(&format!("materials/{name}.vtf"))?;
    Texture::parse(&data, largest)
}

/// Any texture that says what the material is, for a small picture.
pub fn picture(content: &Content, name: &str, largest: usize) -> Option<Texture> {
    let m = Material::load(content, name)?;
    let keys = ["$basetexture", "%tooltexture", "$iris", "$normalmap"];
    keys.iter().find_map(|k| texture(content, &m, k, largest))
}

/// The second texture of a material that blends two.
pub fn second(content: &Content, name: &str, largest: usize) -> Option<Texture> {
    let m = Material::load(content, name).filter(blends)?;
    texture(content, &m, "$basetexture2", largest)
}

fn blends(m: &Material) -> bool {
    m.shader.contains("worldvertextransition")
}

/// Materials with two textures to paint terrain with. Goes by their names first, because opening
/// every material of the game takes long.
pub fn for_terrain(content: &Content) -> Vec<String> {
    let mut all = content.list("materials", ".vmt");
    let likely = |n: &String| n.contains("blend") || n.starts_with("nature/");
    let shows = |m: &Material| {
        ["$basetexture", "$basetexture2"].iter().all(|k| {
            let name = m.get(k).map(|n| n.strip_suffix(".vtf").unwrap_or(n));
            name.is_some_and(|n| content.has(&format!("materials/{n}.vtf")))
        })
    };
    let fits = |n: &String| Material::load(content, n).is_some_and(|m| blends(&m) && shows(&m));
    all.retain(|n| likely(n) && fits(n));
    // Grass, sand and rock from the game come before leftovers of single maps.
    all.sort_by_key(|n| (!n.starts_with("nature/"), n.clone()));
    all
}

/// Whether light goes through it: glass, water, fences and leaves.
pub fn see_through(content: &Content, name: &str) -> bool {
    Material::load(content, name).is_some_and(|m| {
        let on = ["$translucent", "$additive", "$alphatest"];
        let thin = m.number("$alpha").is_some_and(|a| a < 1.0);
        thin || m.shader.starts_with("water") || on.iter().any(|k| m.on(k))
    })
}

/// Left, top, right and bottom of what a texture shows, in pixels. Doors often fill only a part
/// of their texture, with plain black around it.
pub fn shown(t: &Texture) -> [f64; 4] {
    let whole = [0.0, 0.0, t.width as f64, t.height as f64];
    let m = t.small(512);
    let (w, h) = (m.width, m.height);
    if m.data.len() < w * h * 4 || w < 16 || h < 16 {
        return whole;
    }
    let black = |x: usize, y: usize| m.data[(y * w + x) * 4..][..3].iter().all(|c| *c < 20);
    let share = |n: usize, of: usize| n as f64 > of as f64 * 0.95;
    let column = |x: &usize| share((0..h).filter(|y| black(*x, *y)).count(), h);
    let left = (0..w).take_while(column).count();
    let right = w - (left..w).rev().take_while(column).count();
    // Rows count only between the edges found so far.
    let row = |y: &usize| {
        share(
            (left..right).filter(|x| black(*x, *y)).count(),
            right - left,
        )
    };
    let top = (0..h).take_while(row).count();
    let bottom = h - (top..h).rev().take_while(row).count();
    // A mostly black texture is meant to be that way.
    if (right - left) * 2 < w || (bottom - top) * 2 < h {
        return whole;
    }
    // One more pixel off a cut edge, or a thin dark line stays.
    let start = |n: usize| if n > 0 { n + 1 } else { 0 } as f64;
    let end = |n: usize, of: usize| if n < of { n - 1 } else { of } as f64;
    let (x, y) = (whole[2] / w as f64, whole[3] / h as f64);
    [
        start(left) * x,
        start(top) * y,
        end(right, w) * x,
        end(bottom, h) * y,
    ]
}

impl Look {
    /// `None` when the game has no such material.
    pub fn load(content: &Content, name: &str, largest: usize) -> Option<Look> {
        let m = Material::load(content, name)?;
        let texture = |key: &str| texture(content, &m, key, largest);
        // Some materials have no main texture, only one for an effect or for the old editor.
        let first = ["$basetexture", "%tooltexture", "$iris"];
        let plain: Option<([f32; 3], f32)> = match m.shader.as_str() {
            s if s.starts_with("water") => Some(([0.25, 0.5, 0.58], 0.7)),
            s if s.contains("reflective") => Some(([0.72, 0.78, 0.82], 1.0)),
            _ => None,
        };
        let main = match plain {
            Some(_) => None,
            None => first.iter().find_map(|k| texture(k)),
        };
        let alpha = m.number("$alpha").unwrap_or(1.0).clamp(0.0, 1.0);
        let color = m.color("$color2").or(m.color("$color"));
        let (color, alpha) = plain.unwrap_or((color.unwrap_or([1.0; 3]), alpha));
        Some(Look {
            main,
            second: texture("$basetexture2").filter(|_| blends(&m)),
            plain: plain.is_some(),
            color,
            alpha,
            translucent: m.on("$translucent") || m.on("$additive"),
            alpha_test: m.on("$alphatest"),
            two_sided: m.on("$nocull"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vtf::{Format, Mip};

    fn picture(lit: impl Fn(usize, usize) -> bool) -> Texture {
        let of = |i: usize| if lit(i % 64, i / 64) { 150 } else { 3 };
        let data = (0..64 * 128).flat_map(|i| [of(i), of(i), of(i), 255]);
        Texture {
            width: 128,
            height: 256,
            format: Format::Rgba,
            mips: vec![Mip {
                width: 64,
                height: 128,
                data: data.collect(),
            }],
        }
    }

    #[test]
    fn the_black_edge_of_a_door_is_left_out() {
        let door = picture(|x, y| x < 54 && y >= 16);
        assert_eq!(shown(&door), [0.0, 34.0, 106.0, 256.0]);
        let whole = [0.0, 0.0, 128.0, 256.0];
        assert_eq!(shown(&picture(|_, _| true)), whole);
        assert_eq!(shown(&picture(|_, _| false)), whole);
        assert_eq!(shown(&picture(|x, _| x < 20)), whole);
    }
}
