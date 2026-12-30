pub type Vec3 = [f64; 3];

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: Vec3, k: f64) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn unit(a: Vec3) -> Option<Vec3> {
    let len = dot(a, a).sqrt();
    (len.is_finite() && len > 1e-9).then(|| mul(a, 1.0 / len))
}
pub fn mix(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    add(a, mul(sub(b, a), t))
}

/// Every number in the text, ignoring brackets.
pub fn numbers(text: &str) -> Vec<f64> {
    text.split(|c: char| c.is_whitespace() || "()[]{}".contains(c))
        .filter(|w| !w.is_empty())
        .map(|w| {
            w.parse()
                .ok()
                .filter(|n: &f64| n.is_finite())
                .unwrap_or(0.0)
        })
        .collect()
}

pub fn vec3(text: &str) -> Option<Vec3> {
    numbers(text).get(..3)?.try_into().ok()
}
