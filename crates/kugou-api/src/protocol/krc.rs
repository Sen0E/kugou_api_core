use std::io::Read as _;

use flate2::read::ZlibDecoder;

use crate::Error;

const HEADER: &[u8; 4] = b"krc1";
const XOR_KEY: [u8; 16] = [
    64, 71, 97, 119, 94, 50, 116, 71, 81, 54, 49, 45, 206, 210, 110, 105,
];

/// Decode KRC bytes into UTF-8 lyrics.
///
/// # Errors
///
/// Returns [`Error::Decode`] for an invalid header, zlib stream, or UTF-8 body.
pub fn decode(bytes: &[u8]) -> Result<String, Error> {
    let payload = bytes.strip_prefix(HEADER).ok_or(Error::Decode)?;
    let decrypted = payload
        .iter()
        .enumerate()
        .map(|(index, byte)| byte ^ XOR_KEY[index % XOR_KEY.len()])
        .collect::<Vec<_>>();
    let mut decoder = ZlibDecoder::new(decrypted.as_slice());
    let mut lyrics = String::new();
    decoder
        .read_to_string(&mut lyrics)
        .map_err(|_| Error::Decode)?;
    Ok(lyrics)
}

/// Decode a base64-wrapped KRC payload.
///
/// # Errors
///
/// Returns [`Error::Decode`] for malformed base64 or invalid KRC data.
pub fn decode_base64(encoded: &str) -> Result<String, Error> {
    use base64::Engine as _;

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| Error::Decode)?;
    decode(&bytes)
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn rejects_non_krc_data() {
        assert!(decode(b"not a KRC file").is_err());
    }
}
