//! Makes texture files (VTF) out of pictures.

use crate::mesh::{Paint, See};
use image::{imageops, ImageFormat, RgbaImage};
use std::io::Cursor;

/// Larger pictures cost players a lot of memory.
const LARGEST: u32 = 2048;

/// The picture with its colour over it, in a size graphics cards like.
pub fn picture(paint: &Paint) -> Option<RgbaImage> {
    let mut out = match &paint.picture {
        Some(data) => image::load_from_memory(data).ok()?.to_rgba8(),
        None => RgbaImage::from_pixel(16, 16, image::Rgba([255; 4])),
    };
    let near = |n: u32| {
        let up = n.max(1).next_power_of_two();
        // To the size that is closest.
        let to = if up > n && (up - n) > (n - up / 2) {
            up / 2
        } else {
            up
        };
        to.clamp(4, LARGEST)
    };
    let (w, h) = (near(out.width()), near(out.height()));
    if (w, h) != out.dimensions() {
        out = imageops::resize(&out, w, h, imageops::FilterType::CatmullRom);
    }
    for p in out.pixels_mut() {
        for i in 0..4 {
            p[i] = (f64::from(p[i]) * paint.color[i]).round().clamp(0.0, 255.0) as u8;
        }
        if paint.see == See::Solid {
            p[3] = 255;
        }
    }
    Some(out)
}

/// A PNG for the window. Nothing for a plain colour or a picture that can't be read.
pub fn small(paint: &Paint) -> Option<Vec<u8>> {
    let data = paint.picture.as_ref()?;
    let mut p = image::load_from_memory(data).ok()?;
    if p.width().max(p.height()) > 512 {
        p = p.thumbnail(512, 512);
    }
    let mut out = Cursor::new(Vec::new());
    p.to_rgba8().write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn half(p: &RgbaImage) -> RgbaImage {
    let (w, h) = ((p.width() / 2).max(1), (p.height() / 2).max(1));
    RgbaImage::from_fn(w, h, |x, y| {
        let from = |x: u32, y: u32| p.get_pixel(x.min(p.width() - 1), y.min(p.height() - 1)).0;
        let four = [
            from(x * 2, y * 2),
            from(x * 2 + 1, y * 2),
            from(x * 2, y * 2 + 1),
            from(x * 2 + 1, y * 2 + 1),
        ];
        image::Rgba(
            [0, 1, 2, 3].map(|i| (four.iter().map(|c| u32::from(c[i])).sum::<u32>() / 4) as u8),
        )
    })
}

/// Squeezes a picture the way graphics cards read it: DXT1, or DXT5 with see-through parts.
fn squeeze(p: &RgbaImage, clear: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for y in (0..p.height()).step_by(4) {
        for x in (0..p.width()).step_by(4) {
            let cell: [[u8; 4]; 16] = std::array::from_fn(|i| {
                let i = i as u32;
                p.get_pixel(
                    (x + i % 4).min(p.width() - 1),
                    (y + i / 4).min(p.height() - 1),
                )
                .0
            });
            if clear {
                alpha(&cell, &mut out);
            }
            color(&cell, &mut out);
        }
    }
    out
}

fn far(a: [i32; 3], b: [i32; 3]) -> i32 {
    (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum()
}

fn color(cell: &[[u8; 4]; 16], out: &mut Vec<u8>) {
    let c = cell.map(|p| [i32::from(p[0]), i32::from(p[1]), i32::from(p[2])]);
    let mut ends = (0, 0, -1);
    for i in 0..16 {
        for j in i + 1..16 {
            let d = far(c[i], c[j]);
            if d > ends.2 {
                ends = (i, j, d);
            }
        }
    }
    let small = |c: [i32; 3]| {
        (((c[0] * 31 + 127) / 255) << 11
            | ((c[1] * 63 + 127) / 255) << 5
            | ((c[2] * 31 + 127) / 255)) as u16
    };
    let wide = |c: u16| {
        let c = i32::from(c);
        [
            (c >> 11) * 255 / 31,
            (c >> 5 & 63) * 255 / 63,
            (c & 31) * 255 / 31,
        ]
    };
    let (mut a, mut b) = (small(c[ends.0]), small(c[ends.1]));
    if a < b {
        std::mem::swap(&mut a, &mut b);
    }
    let mut picks = 0u32;
    // When both are the same, 0 for every pixel is right.
    if a != b {
        let (x, y) = (wide(a), wide(b));
        let between = |k: i32| [0, 1, 2].map(|i| (x[i] * (3 - k) + y[i] * k) / 3);
        let shades = [x, y, between(1), between(2)];
        for (i, p) in c.iter().enumerate() {
            let best = (0..4).min_by_key(|s| far(shades[*s], *p)).unwrap_or(0);
            picks |= (best as u32) << (i * 2);
        }
    }
    out.extend(a.to_le_bytes());
    out.extend(b.to_le_bytes());
    out.extend(picks.to_le_bytes());
}

fn alpha(cell: &[[u8; 4]; 16], out: &mut Vec<u8>) {
    let all = cell.map(|p| i32::from(p[3]));
    let (high, low) = (
        *all.iter().max().unwrap_or(&255),
        *all.iter().min().unwrap_or(&255),
    );
    let mut picks = 0u64;
    if high != low {
        let shade = |k: i32| match k {
            0 => high,
            1 => low,
            k => (high * (8 - k) + low * (k - 1)) / 7,
        };
        for (i, a) in all.iter().enumerate() {
            let best = (0..8).min_by_key(|k| (shade(*k) - a).abs()).unwrap_or(0);
            picks |= (best as u64) << (i * 3);
        }
    }
    out.extend([high as u8, low as u8]);
    out.extend(&picks.to_le_bytes()[..6]);
}

/// The whole file, with smaller versions for far away.
pub fn vtf(p: &RgbaImage) -> Vec<u8> {
    let clear = p.pixels().any(|p| p[3] < 255);
    let mut sizes = vec![p.clone()];
    while sizes
        .last()
        .is_some_and(|p| p.width() > 1 || p.height() > 1)
    {
        sizes.extend(sizes.last().map(half));
    }
    // A tiny one the game uses while it loads.
    let tiny = sizes
        .iter()
        .find(|p| p.width() <= 16 && p.height() <= 16)
        .unwrap_or(p);
    let count = f64::from(p.width() * p.height());
    let light = [0, 1, 2].map(|i| {
        let sum: f64 = p
            .pixels()
            .map(|p| (f64::from(p[i]) / 255.0).powf(2.2))
            .sum();
        (sum / count) as f32
    });
    let mut out = b"VTF\0".to_vec();
    let four = |out: &mut Vec<u8>, n: u32| out.extend(n.to_le_bytes());
    let two = |out: &mut Vec<u8>, n: u32| out.extend((n as u16).to_le_bytes());
    for n in [7, 2, 80] {
        four(&mut out, n);
    }
    two(&mut out, p.width());
    two(&mut out, p.height());
    four(&mut out, if clear { 0x2000 } else { 0 });
    two(&mut out, 1);
    two(&mut out, 0);
    four(&mut out, 0);
    for n in light {
        out.extend(n.to_le_bytes());
    }
    four(&mut out, 0);
    out.extend(1f32.to_le_bytes());
    four(&mut out, if clear { 15 } else { 13 });
    out.push(sizes.len() as u8);
    four(&mut out, 13);
    out.extend([tiny.width() as u8, tiny.height() as u8]);
    two(&mut out, 1);
    out.resize(80, 0);
    out.extend(squeeze(tiny, false));
    for p in sizes.iter().rev() {
        out.extend(squeeze(p, clear));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_own_reader_sees_the_same_picture() {
        for see in [See::Solid, See::Through] {
            let look = |x: u32, y: u32| [(x * 4) as u8, (y * 8) as u8, 90, (255 - x * 3) as u8];
            let from = RgbaImage::from_fn(64, 32, |x, y| image::Rgba(look(x, y)));
            let mut png = std::io::Cursor::new(Vec::new());
            from.write_to(&mut png, image::ImageFormat::Png).unwrap();
            let paint = Paint {
                picture: Some(png.into_inner()),
                color: [1.0; 4],
                see,
                ..Paint::plain("a")
            };
            let made = vtf(&picture(&paint).unwrap());
            let t = content::vtf::Texture::parse(&made, 4096).unwrap();
            assert_eq!((t.width, t.height, t.mips.len()), (64, 32, 7));
            let seen = t.small(64);
            for (i, p) in seen.data.as_chunks::<4>().0.iter().enumerate() {
                let want = look(i as u32 % 64, i as u32 / 64);
                for c in 0..if see == See::Through { 4 } else { 3 } {
                    assert!(p[c].abs_diff(want[c]) < 20, "{i} {c}: {} {}", p[c], want[c]);
                }
            }
        }
    }

    #[test]
    fn odd_sizes_and_plain_colours_work() {
        let odd = RgbaImage::from_pixel(300, 100, image::Rgba([200, 100, 0, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        odd.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let paint = Paint {
            picture: Some(png.into_inner()),
            color: [0.5, 1.0, 1.0, 1.0],
            ..Paint::plain("a")
        };
        let p = picture(&paint).unwrap();
        assert_eq!(p.dimensions(), (256, 128));
        assert_eq!(p.get_pixel(3, 3).0, [100, 100, 0, 255]);
        assert_eq!(picture(&Paint::plain("a")).unwrap().dimensions(), (16, 16));
    }
}
