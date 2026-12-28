//! Checked element access for the algorithms that index by a loop counter: an index out of range gives the type's default (or an
//! empty slice) instead of a panic. (Every use is bounded by its loop; the defaults are never read in a well-formed run.)

/// `v[i]`, or the default when `i` is out of range.
pub fn at<T: Copy + Default>(v: &[T], i: usize) -> T {
    v.get(i).copied().unwrap_or_default()
}
/// `v[i] = x`, ignored when `i` is out of range.
pub fn put<T>(v: &mut [T], i: usize, x: T) {
    if let Some(s) = v.get_mut(i) {
        *s = x;
    }
}
/// `&v[a..b]`, or an empty slice when the range is out of range.
pub fn sl<T>(v: &[T], a: usize, b: usize) -> &[T] {
    v.get(a..b).unwrap_or(&[])
}
