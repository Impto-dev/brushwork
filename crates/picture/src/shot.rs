//! Where a picture is taken from.

use scene::math::*;

/// What is in front of the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lens {
    /// As an eye sees it: how wide it looks, in degrees.
    Eye(f64),
    /// Without depth, like a plan: how many units fit across the picture.
    Plan(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub from: Vec3,
    /// A point it looks at.
    pub to: Vec3,
    pub lens: Lens,
    pub width: usize,
    pub height: usize,
    /// Leaves out everything above this height, to look into rooms.
    pub cut: Option<f64>,
    /// Shows roughly how the lights in the map will look.
    pub lit: bool,
    /// Shows things that are invisible in the game, and writes the number on each thing.
    pub labels: bool,
}

/// Straight views without depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Plan {
    Top,
    /// Looking towards +Y.
    Front,
    /// Looking towards -X.
    Side,
}

/// Further than anything in a map.
const FAR: f64 = 60_000.0;

impl Shot {
    pub fn new(from: Vec3, to: Vec3, width: usize, height: usize) -> Shot {
        Shot {
            from,
            to,
            lens: Lens::Eye(80.0),
            width,
            height,
            cut: None,
            lit: false,
            labels: false,
        }
    }

    /// Looks down at a box from this direction on the floor, in degrees. All of it fits.
    pub fn corner(low: Vec3, high: Vec3, turn: f64, width: usize, height: usize) -> Shot {
        let middle = mix(low, high, 0.5);
        let (sin, cos) = turn.to_radians().sin_cos();
        let mut shot = Shot::new(add(middle, [cos, sin, 0.85]), middle, width, height);
        shot.lens = Lens::Eye(50.0);
        let (right, up, ahead) = shot.axes();
        let wide = (50f64.to_radians() / 2.0).tan() * 0.94;
        let tall = wide * height as f64 / width as f64;
        // Every corner of the box says how far back the camera has to go.
        let back = corners(low, high).map(|c| {
            let d = sub(c, middle);
            let side = (dot(d, right).abs() / wide).max(dot(d, up).abs() / tall);
            side - dot(d, ahead)
        });
        let back = back.into_iter().fold(16.0, f64::max);
        shot.from = sub(middle, mul(ahead, back));
        shot
    }

    /// A straight view in which all of the box fits.
    pub fn plan(low: Vec3, high: Vec3, plan: Plan, width: usize, height: usize) -> Shot {
        let middle = mix(low, high, 0.5);
        let ahead = match plan {
            Plan::Top => [0.0, 0.0, -1.0],
            Plan::Front => [0.0, 1.0, 0.0],
            Plan::Side => [-1.0, 0.0, 0.0],
        };
        let mut shot = Shot::new(sub(middle, mul(ahead, FAR)), middle, width, height);
        let (right, up, _) = shot.axes();
        let size = sub(high, low);
        let across = |axis: Vec3| (0..3).map(|n| (size[n] * axis[n]).abs()).sum::<f64>();
        let tall = across(up) * width as f64 / height as f64;
        shot.lens = Lens::Plan(across(right).max(tall).max(16.0) * 1.12);
        shot
    }

    /// Right, up and ahead.
    pub(crate) fn axes(&self) -> (Vec3, Vec3, Vec3) {
        let ahead = unit(sub(self.to, self.from)).unwrap_or([1.0, 0.0, 0.0]);
        // Looking straight down, the top of the picture is +Y.
        let right = unit(cross(ahead, [0.0, 0.0, 1.0])).unwrap_or([1.0, 0.0, 0.0]);
        (right, cross(right, ahead), ahead)
    }

    /// Pixels for one unit, at a distance of one unit for an eye.
    pub(crate) fn scale(&self, width: usize) -> f64 {
        match self.lens {
            Lens::Eye(wide) => width as f64 / 2.0 / (wide.to_radians() / 2.0).tan(),
            Lens::Plan(across) => width as f64 / across,
        }
    }
}

pub(crate) fn corners(low: Vec3, high: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|i| [0, 1, 2].map(|n| if i >> n & 1 == 1 { high[n] } else { low[n] }))
}
