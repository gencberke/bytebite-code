//! Shared framing for a single QUIC stream. Normal responses are JSON objects.
//! A zero byte instead introduces a big-endian decoded length and one zlib stream.
use miniz_oxide::{
    deflate::compress_to_vec_zlib,
    inflate::{
        TINFLStatus,
        core::{DecompressorOxide, decompress, inflate_flags},
    },
};

pub const ALPN: &[u8] = b"bytebite/workspace/1";
pub const MAX_REQUEST: usize = 384 * 1024;
pub const MAX_RESPONSE: usize = 4 * 1024 * 1024;

/// QUIC starts all streams at priority zero. Queue large bodies behind
/// interactive messages while both have data pending on the same connection.
pub const BULK_THRESHOLD: usize = 32 * 1024;
pub const BULK_PRIORITY: i32 = -1;

const ZLIB: u8 = 0;
const HEADER: usize = 5;
const MIN_COMPRESS: usize = 2048;

/// The host uses this for agent replies and file chunks. Each starts an independent
/// dictionary. Leave small messages and savings below one eighth alone.
pub fn encode_response(bytes: Vec<u8>) -> Vec<u8> {
    if !(MIN_COMPRESS..=MAX_RESPONSE).contains(&bytes.len()) {
        return bytes;
    }
    let compressed = compress_to_vec_zlib(&bytes, 1);
    if HEADER + compressed.len() > bytes.len() - bytes.len() / 8 {
        return bytes;
    }
    let mut frame = Vec::with_capacity(HEADER + compressed.len());
    frame.push(ZLIB);
    frame.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    frame.extend_from_slice(&compressed);
    frame
}

/// Validate length, zlib checksum and exact stream consumption before handing
/// the original bytes to the client's existing JSON parser.
pub fn decode_response(bytes: Vec<u8>) -> Option<Vec<u8>> {
    if bytes.len() > MAX_RESPONSE {
        return None;
    }
    match bytes.first()? {
        b'{' => return Some(bytes),
        &ZLIB => {}
        _ => return None,
    }
    let size = u32::from_be_bytes(bytes.get(1..HEADER)?.try_into().ok()?) as usize;
    if !(1..=MAX_RESPONSE).contains(&size) {
        return None;
    }
    let input = &bytes[HEADER..];
    let mut output = vec![0; size];
    let flags = inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER
        | inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let (status, consumed, written) = decompress(
        &mut Box::<DecompressorOxide>::default(),
        input,
        &mut output,
        0,
        flags,
    );
    (status == TINFLStatus::Done && consumed == input.len() && written == size && output[0] == b'{')
        .then_some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(size: usize) -> Vec<u8> {
        let prefix = r#"{"kind":"agent","reply":{"kind":"text","chunk":{"text":""#;
        let suffix = r#""}}}"#;
        format!(
            "{prefix}{}{suffix}",
            "x".repeat(size - prefix.len() - suffix.len())
        )
        .into_bytes()
    }

    #[test]
    fn ordinary_json_stays_readable_without_a_header() {
        for bytes in [br#"{"kind":"denied"}"#.to_vec(), text(MIN_COMPRESS - 1)] {
            assert_eq!(encode_response(bytes.clone()), bytes);
            assert_eq!(decode_response(bytes.clone()), Some(bytes));
        }
        let large = text(MAX_RESPONSE);
        assert_eq!(decode_response(large.clone()), Some(large));
    }

    #[test]
    fn transcript_round_trips_as_one_independent_response() {
        let rows = (0..256).map(|i| format!(
            r#"{{"id":"item-{i}","sessionId":"project-1","turnId":"turn-{}","position":{i},"kind":"tool","completed":true,"text":{{"preview":"İstanbul → test {i} ✓","complete":true}}}}"#, i / 8,
        )).collect::<Vec<_>>().join(",");
        let bytes = format!(
            r#"{{"kind":"agent","reply":{{"kind":"activity","page":{{"entries":[{rows}]}}}}}}"#
        )
        .into_bytes();
        let encoded = encode_response(bytes.clone());
        eprintln!(
            "Transcript {} → {} bytes ({:.1}% saved)",
            bytes.len(),
            encoded.len(),
            100.0 * (1.0 - encoded.len() as f64 / bytes.len() as f64)
        );
        assert!(encoded.len() < bytes.len() / 2);
        assert_eq!(decode_response(encoded), Some(bytes));
    }

    #[test]
    fn both_wire_and_decoded_sizes_are_bounded() {
        let bytes = text(MAX_RESPONSE);
        assert_eq!(decode_response(encode_response(bytes.clone())), Some(bytes));
        let oversized = text(MAX_RESPONSE + 1);
        let mut bomb = vec![ZLIB];
        bomb.extend_from_slice(&(MAX_RESPONSE as u32).to_be_bytes());
        bomb.extend_from_slice(&compress_to_vec_zlib(&oversized, 1));
        assert!(decode_response(oversized).is_none());
        assert!(decode_response(bomb.clone()).is_none());
        bomb[1..HEADER].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(decode_response(bomb).is_none());
    }

    #[test]
    fn reject_truncation_corruption_false_lengths_and_trailing_data() {
        let encoded = encode_response(text(8192));
        assert_eq!(encoded[0], ZLIB);
        for len in [0, 1, HEADER - 1, HEADER, encoded.len() - 1] {
            assert!(decode_response(encoded[..len].to_vec()).is_none());
        }
        let mut corrupt = encoded.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        assert!(decode_response(corrupt).is_none());
        let mut longer = encoded.clone();
        longer[1..HEADER].copy_from_slice(&8193u32.to_be_bytes());
        assert!(decode_response(longer).is_none());
        let mut trailing = encoded;
        trailing.push(0);
        assert!(decode_response(trailing).is_none());
        assert!(decode_response(vec![0xff; 32]).is_none());
    }
}
