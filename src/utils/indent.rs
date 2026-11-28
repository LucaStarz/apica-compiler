#[inline]
pub fn calculate_indent<'a>(old: &str, new_buf: &'a mut [u8]) -> &'a str {
    const STEP: &[u8] = b"  ";
    let old_bytes = old.as_bytes();
    let copy_len = new_buf.len().min(old_bytes.len());
    let new_len = new_buf.len().min(copy_len + STEP.len());
    let step_len = new_len - copy_len;

    new_buf[..copy_len].copy_from_slice(&old_bytes[..copy_len]);
    new_buf[copy_len..new_len].copy_from_slice(&STEP[..step_len]);
    unsafe { core::str::from_utf8_unchecked(&new_buf[..new_len]) }
}