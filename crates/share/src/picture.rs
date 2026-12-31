//! The picture in the Workshop. Steam only takes one kind of JPEG.

pub const SIZE: usize = 512;

/// Says what is wrong with it, if anything: it must be a plain (baseline) JPEG of 512 by 512 with
/// colours at half size, under 1 MB.
pub fn check(jpeg: &[u8]) -> Result<(), String> {
    let bad = |what: &str| Err(format!("The picture can't be used: {what}."));
    if jpeg.len() >= 1_000_000 {
        return bad("it is over 1 MB");
    }
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return bad("it is not a JPEG");
    }
    let mut at = 2;
    while let Some([0xff, kind, a, b]) = jpeg.get(at..at + 4) {
        let size = usize::from(*a) << 8 | usize::from(*b);
        if matches!(kind, 0xc0..=0xcf) && ![0xc4, 0xc8, 0xcc].contains(kind) {
            let Some(d) = jpeg.get(at + 4..at + 2 + size).filter(|d| d.len() >= 15) else {
                break;
            };
            let number = |i: usize| usize::from(d[i]) << 8 | usize::from(d[i + 1]);
            return if *kind != 0xc0 {
                bad("it is not a baseline JPEG")
            } else if (number(1), number(3)) != (SIZE, SIZE) {
                bad("it is not 512 by 512")
            } else if d[5] != 3 || (d[7], d[10], d[13]) != (0x22, 0x11, 0x11) {
                bad("its colours are stored in a way Steam refuses")
            } else {
                Ok(())
            };
        }
        at += 2 + size;
    }
    bad("it is damaged")
}
