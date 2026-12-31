//! Live text fragments: one appended fragment is published as pieces of at most
//! 64 KiB, each ending on a character boundary.

pub(super) const PIECE_BYTES: usize = 64 * 1024;

/// The pieces of one appended fragment with the trim each piece carries. An
/// empty fragment is one empty piece; only the last piece carries the trim.
pub(super) fn pieces(fragment: &str, trim_start_bytes: u32) -> impl Iterator<Item = (&str, u32)> {
    let mut start: usize = 0;
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let mut end = start.saturating_add(PIECE_BYTES).min(fragment.len());
        while !fragment.is_char_boundary(end) {
            end -= 1;
        }
        let piece = &fragment[start..end];
        start = end;
        done = end == fragment.len();
        Some((piece, if done { trim_start_bytes } else { 0 }))
    })
}

/// Whether a fragment is published as itself, without splitting.
pub(super) fn fits_one_piece(fragment: &str) -> bool {
    fragment.len() <= PIECE_BYTES
}

/// How many published events one appended fragment becomes.
pub(super) fn piece_count(fragment: &str) -> Result<u32, &'static str> {
    u32::try_from(pieces(fragment, 0).count()).map_err(|_| "History sequence exhausted")
}
