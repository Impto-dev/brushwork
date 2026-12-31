//! Textures, ready to be read one pixel at a time.

use content::{look::Look, model::Model, Content};
use std::collections::HashMap;
use std::sync::Arc;

/// Sharp enough for a picture, and small enough to keep many of them.
const LARGEST: usize = 512;

pub struct Skin {
    /// The size maps measure in, which can be larger than what we keep.
    pub size: [f32; 2],
    main: Option<Sizes>,
    second: Option<Sizes>,
    pub color: [f32; 3],
    pub alpha: f32,
    pub translucent: bool,
    pub alpha_test: bool,
    pub two_sided: bool,
    /// The game has no such material.
    pub missing: bool,
}

/// The same picture at every size, biggest first.
struct Sizes(Vec<(usize, usize, Vec<u8>)>);

impl Sizes {
    fn new(t: &content::vtf::Texture) -> Sizes {
        let first = t.small(LARGEST);
        let mut all = vec![(first.width, first.height, first.data)];
        while let Some((w, h, data)) = all.last().filter(|s| s.0 > 1 || s.1 > 1) {
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let mut next = Vec::with_capacity(nw * nh * 4);
            for y in 0..nh {
                for x in 0..nw {
                    for c in 0..4 {
                        let at = |dx: usize, dy: usize| {
                            let (x, y) = ((x * 2 + dx).min(w - 1), (y * 2 + dy).min(h - 1));
                            u32::from(data[(y * w + x) * 4 + c])
                        };
                        next.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8);
                    }
                }
            }
            all.push((nw, nh, next));
        }
        Sizes(all)
    }

    /// `step` is how much of the texture one pixel of the picture covers.
    fn at(&self, uv: [f32; 2], step: f32) -> [f32; 4] {
        let (w, h, _) = self.0[0];
        let level = (step * w.max(h) as f32).max(1.0).log2().round() as usize;
        let (w, h, data) = &self.0[level.min(self.0.len() - 1)];
        let place = |t: f32, n: usize| (((t - t.floor()) * n as f32) as usize).min(n - 1);
        let i = (place(uv[1], *h) * w + place(uv[0], *w)) * 4;
        std::array::from_fn(|c| f32::from(data[i + c]) / 255.0)
    }
}

impl Skin {
    pub fn plain(color: [f32; 3]) -> Skin {
        Skin {
            size: [128.0; 2],
            main: None,
            second: None,
            color,
            alpha: 1.0,
            translucent: false,
            alpha_test: false,
            two_sided: false,
            missing: false,
        }
    }

    fn load(content: &Content, name: &str, empty: bool) -> Skin {
        let Some(l) = Look::load(content, name, LARGEST) else {
            // Without the game every material gets its own colour.
            let color = if empty { tint(name) } else { [1.0; 3] };
            return Skin {
                missing: !empty,
                ..Skin::plain(color)
            };
        };
        let sizes = |t: &Option<content::vtf::Texture>| t.as_ref().map(Sizes::new);
        let size = l
            .main
            .as_ref()
            .map_or([128.0; 2], |t| [t.width, t.height].map(|n| n as f32));
        Skin {
            size,
            main: sizes(&l.main),
            second: sizes(&l.second),
            color: l.color,
            alpha: l.alpha,
            translucent: l.translucent || l.alpha < 1.0,
            alpha_test: l.alpha_test,
            two_sided: l.two_sided,
            missing: false,
        }
    }

    pub fn at(&self, uv: [f32; 2], step: f32, blend: f32) -> [f32; 4] {
        if self.missing {
            // The game's own sign for this: purple and black squares.
            let odd = ((uv[0] * 8.0).floor() + (uv[1] * 8.0).floor()) as i64 & 1 == 1;
            return if odd {
                [0.02, 0.02, 0.02, 1.0]
            } else {
                [0.9, 0.0, 0.9, 1.0]
            };
        }
        let mut out = self.main.as_ref().map_or([1.0; 4], |m| m.at(uv, step));
        if let Some(second) = self.second.as_ref().filter(|_| blend > 0.0) {
            let other = second.at(uv, step);
            (0..4).for_each(|c| out[c] += (other[c] - out[c]) * blend);
        }
        if !self.translucent && !self.alpha_test {
            out[3] = 1.0;
        }
        (0..3).for_each(|c| out[c] *= self.color[c]);
        out[3] *= self.alpha;
        out
    }
}

fn tint(name: &str) -> [f32; 3] {
    let mix = |h: u32, b: u8| (h ^ u32::from(b)).wrapping_mul(16_777_619);
    let h = name.bytes().fold(2_166_136_261, mix);
    [0, 8, 16].map(|n| 0.45 + (h >> n & 255) as f32 / 255.0 * 0.45)
}

/// Everything read for earlier pictures.
#[derive(Default)]
pub struct Store {
    skins: HashMap<String, Arc<Skin>>,
    models: HashMap<(String, usize), Option<Arc<Model>>>,
}

impl Store {
    pub fn skin(&mut self, content: &Content, name: &str) -> Arc<Skin> {
        let empty = content.is_empty();
        let new = || Arc::new(Skin::load(content, name, empty));
        self.skins.entry(name.into()).or_insert_with(new).clone()
    }

    pub fn model(&mut self, content: &Content, path: &str, skin: usize) -> Option<Arc<Model>> {
        let new = || Model::load(content, path, skin).map(Arc::new);
        self.models
            .entry((path.into(), skin))
            .or_insert_with(new)
            .clone()
    }

    /// Forgets everything, such as when addons have arrived.
    pub fn clear(&mut self) {
        *self = Store::default();
    }
}
