//! Texture files (VTF). DXT data goes to the graphics card as it is; the rest becomes RGBA.

use crate::bytes;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Dxt1,
    Dxt3,
    Dxt5,
    Rgba,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mip {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    /// Size in the file. Maps measure textures in these pixels.
    pub width: usize,
    pub height: usize,
    pub format: Format,
    /// Biggest first.
    pub mips: Vec<Mip>,
}

/// Bytes for one picture, or `None` for formats we do not know.
fn image_size(format: u32, w: usize, h: usize) -> Option<usize> {
    let blocks = w.div_ceil(4) * h.div_ceil(4);
    Some(match format {
        13 | 20 => blocks * 8,
        14 | 15 => blocks * 16,
        5 | 8 => w * h,
        4 | 6 | 17 | 18 | 19 | 21 => w * h * 2,
        2 | 3 => w * h * 3,
        0 | 1 | 11 | 12 | 16 => w * h * 4,
        24 => w * h * 8,
        _ => return None,
    })
}

fn to_rgba(format: u32, d: &[u8]) -> Vec<u8> {
    let wide = |v: u16, bits: u16| (u32::from(v) * 255 / ((1u32 << bits) - 1)) as u8;
    let each = |n: usize, f: &dyn Fn(&[u8]) -> [u8; 4]| d.chunks_exact(n).flat_map(f).collect();
    let short = |p: &[u8]| u16::from_le_bytes([p[0], p[1]]);
    match format {
        0 => d.to_vec(),
        1 => each(4, &|p| [p[3], p[2], p[1], p[0]]),
        2 => each(3, &|p| [p[0], p[1], p[2], 255]),
        3 => each(3, &|p| [p[2], p[1], p[0], 255]),
        4 => each(2, &|p| {
            let v = short(p);
            [wide(v & 31, 5), wide(v >> 5 & 63, 6), wide(v >> 11, 5), 255]
        }),
        5 => each(1, &|p| [p[0], p[0], p[0], 255]),
        6 => each(2, &|p| [p[0], p[0], p[0], p[1]]),
        8 => each(1, &|p| [255, 255, 255, p[0]]),
        11 => each(4, &|p| [p[1], p[2], p[3], p[0]]),
        12 => each(4, &|p| [p[2], p[1], p[0], p[3]]),
        16 => each(4, &|p| [p[2], p[1], p[0], 255]),
        17 => each(2, &|p| {
            let v = short(p);
            [wide(v >> 11, 5), wide(v >> 5 & 63, 6), wide(v & 31, 5), 255]
        }),
        18 | 21 => each(2, &|p| {
            let v = short(p);
            let alpha = if format == 18 || v >> 15 == 1 { 255 } else { 0 };
            [
                wide(v >> 10 & 31, 5),
                wide(v >> 5 & 31, 5),
                wide(v & 31, 5),
                alpha,
            ]
        }),
        19 => each(2, &|p| {
            let v = short(p);
            [
                wide(v >> 8 & 15, 4),
                wide(v >> 4 & 15, 4),
                wide(v & 15, 4),
                wide(v >> 12, 4),
            ]
        }),
        // Half floats, 1.0 is white.
        _ => each(8, &|p| {
            let half = |i: usize| {
                let v = u16::from_le_bytes([p[i], p[i + 1]]);
                let (e, m) = (i32::from(v >> 10 & 31), f32::from(v & 1023) / 1024.0);
                let n = if e == 0 {
                    m * 2f32.powi(-14)
                } else {
                    (1.0 + m) * 2f32.powi(e - 15)
                };
                if v >> 15 == 1 {
                    0
                } else {
                    (n * 255.0) as u8
                }
            };
            [half(0), half(2), half(4), half(6)]
        }),
    }
}

/// Unpacks DXT blocks, for small pictures shown outside the 3D view.
fn unpack(format: Format, mip: &Mip) -> Vec<u8> {
    let mut out = vec![0; mip.width * mip.height * 4];
    let size = if format == Format::Dxt1 { 8 } else { 16 };
    let across = mip.width.div_ceil(4);
    for (n, block) in mip.data.chunks_exact(size).enumerate() {
        let colors = &block[size - 8..];
        let two = [0, 2].map(|i| u16::from_le_bytes([colors[i], colors[i + 1]]));
        let wide = |c: u16| {
            [
                (c >> 11) * 255 / 31,
                (c >> 5 & 63) * 255 / 63,
                (c & 31) * 255 / 31,
            ]
        };
        let (a, b) = (wide(two[0]), wide(two[1]));
        let mix = |x: u16, y: u16, by: u16| [0, 1, 2].map(|i| (a[i] * x + b[i] * y) / by);
        let clear = format == Format::Dxt1 && two[0] <= two[1];
        let table = match clear {
            true => [a, b, mix(1, 1, 2), [0; 3]],
            false => [a, b, mix(2, 1, 3), mix(1, 2, 3)],
        };
        let picks = u32::from_le_bytes(colors[4..8].try_into().unwrap());
        for i in 0..16 {
            let (x, y) = (n % across * 4 + i % 4, n / across * 4 + i / 4);
            if x >= mip.width || y >= mip.height {
                continue;
            }
            let pick = (picks >> (i * 2) & 3) as usize;
            let alpha = match format {
                Format::Dxt3 => (block[i / 2] >> (i % 2 * 4) & 15) * 17,
                Format::Dxt5 => {
                    let (a, b) = (u32::from(block[0]), u32::from(block[1]));
                    let bits = u64::from_le_bytes(block[..8].try_into().unwrap()) >> 16;
                    let v = match (bits >> (i * 3) & 7) as u32 {
                        0 => a,
                        1 => b,
                        n if a > b => (a * (8 - n) + b * (n - 1)) / 7,
                        6 => 0,
                        7 => 255,
                        n => (a * (6 - n) + b * (n - 1)) / 5,
                    };
                    v as u8
                }
                _ if clear && pick == 3 => 0,
                _ => 255,
            };
            let at = (y * mip.width + x) * 4;
            let [r, g, b] = table[pick].map(|c| c as u8);
            out[at..at + 4].copy_from_slice(&[r, g, b, alpha]);
        }
    }
    out
}

impl Texture {
    /// The sharpest size that is no larger than `largest`, as plain RGBA.
    pub fn small(&self, largest: usize) -> Mip {
        let fits = |m: &&Mip| m.width.max(m.height) <= largest;
        let mip = self
            .mips
            .iter()
            .find(fits)
            .unwrap_or(&self.mips[self.mips.len() - 1]);
        let data = match self.format {
            Format::Rgba => mip.data.clone(),
            format => unpack(format, mip),
        };
        Mip { data, ..*mip }
    }

    /// Reads the first frame. Sizes above `largest` are skipped when smaller ones exist.
    pub fn parse(d: &[u8], largest: usize) -> Option<Texture> {
        if !d.starts_with(b"VTF\0") {
            return None;
        }
        let minor = bytes::u32(d, 8)?;
        let width = bytes::u16(d, 16)? as usize;
        let height = bytes::u16(d, 18)? as usize;
        let flags = bytes::u32(d, 20)?;
        let frames = (bytes::u16(d, 24)? as usize).max(1);
        let first_frame = bytes::u16(d, 26)?;
        let format = bytes::u32(d, 52)?;
        let count = (bytes::u8(d, 56)? as usize).clamp(1, 16);
        if width == 0 || height == 0 {
            return None;
        }
        let start = if minor >= 3 {
            let resources = (bytes::size(d, 68)?).min(32);
            (0..resources)
                .map(|i| 80 + i * 8)
                .find(|at| d.get(*at..at + 3) == Some(&[0x30, 0, 0]))
                .and_then(|at| bytes::size(d, at + 4))?
        } else {
            let low = match (bytes::u8(d, 61)? as usize, bytes::u8(d, 62)? as usize) {
                (0, _) | (_, 0) => 0,
                (w, h) => image_size(bytes::u32(d, 57)?, w, h)?,
            };
            bytes::size(d, 12)? + low
        };
        let faces = match flags & 0x4000 {
            0 => 1,
            _ if minor < 5 && first_frame != 0xffff => 7,
            _ => 6,
        };
        let kind = match format {
            13 | 20 => Format::Dxt1,
            14 => Format::Dxt3,
            15 => Format::Dxt5,
            _ => Format::Rgba,
        };
        // Smallest first in the file.
        let mut at = start;
        let mut mips = Vec::new();
        for level in (0..count).rev() {
            let (w, h) = ((width >> level).max(1), (height >> level).max(1));
            let len = image_size(format, w, h)?;
            if level == count - 1 || w.max(h) <= largest {
                let data = d.get(at..at + len)?;
                let data = match kind {
                    Format::Rgba => to_rgba(format, data),
                    _ => data.to_vec(),
                };
                mips.push(Mip {
                    width: w,
                    height: h,
                    data,
                });
            }
            at += len * frames * faces;
        }
        mips.reverse();
        // The graphics card only takes DXT in steps of 4 pixels.
        let top = &mips[0];
        if kind != Format::Rgba && (top.width % 4 != 0 || top.height % 4 != 0) {
            return None;
        }
        Some(Texture {
            width,
            height,
            format: kind,
            mips,
        })
    }
}
