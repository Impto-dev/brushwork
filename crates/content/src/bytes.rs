//! Reading numbers and names out of binary files without ever going past the end.

pub fn u8(d: &[u8], at: usize) -> Option<u8> {
    d.get(at).copied()
}
pub fn u16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        d.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}
pub fn u32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        d.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}
/// A count or offset. Negative numbers are damage, so they give `None`.
pub fn size(d: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32(d, at)? as i32).ok()
}
pub fn f32(d: &[u8], at: usize) -> Option<f32> {
    u32(d, at).map(f32::from_bits)
}
/// Text that ends with a zero byte.
pub fn text(d: &[u8], at: usize) -> Option<String> {
    let rest = d.get(at..)?;
    let end = rest.iter().position(|b| *b == 0)?;
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}
