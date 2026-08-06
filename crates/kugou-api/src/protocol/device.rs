use std::sync::Mutex;

use crate::Error;

const ALPHANUMERIC: &[u8] = b"1234567890ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const NUMERIC: &[u8] = b"1234567890";

/// Random source injected into device generation and cryptographic protocols.
pub trait RandomSource: Send + Sync {
    /// Fill the destination with random bytes.
    ///
    /// # Errors
    ///
    /// Returns an internal error if the entropy source is unavailable.
    fn fill_bytes(&self, destination: &mut [u8]) -> Result<(), Error>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRandom;

impl RandomSource for SystemRandom {
    fn fill_bytes(&self, destination: &mut [u8]) -> Result<(), Error> {
        getrandom::fill(destination).map_err(|_| Error::Internal)
    }
}

/// Deterministic source for golden tests. Bytes repeat once exhausted.
#[derive(Debug)]
pub struct FixedRandom {
    bytes: Vec<u8>,
    cursor: Mutex<usize>,
}

impl FixedRandom {
    /// Build a repeating deterministic source.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidArgument`] when `bytes` is empty.
    pub fn new(bytes: Vec<u8>) -> Result<Self, Error> {
        if bytes.is_empty() {
            return Err(Error::InvalidArgument {
                field: "bytes".into(),
                message: "fixed random input must not be empty".into(),
            });
        }
        Ok(Self {
            bytes,
            cursor: Mutex::new(0),
        })
    }
}

impl RandomSource for FixedRandom {
    fn fill_bytes(&self, destination: &mut [u8]) -> Result<(), Error> {
        let mut cursor = self.cursor.lock().map_err(|_| Error::Internal)?;
        for byte in destination {
            *byte = self.bytes[*cursor % self.bytes.len()];
            *cursor += 1;
        }
        Ok(())
    }
}

/// Generate protocol-compatible uppercase alphanumeric data.
///
/// # Errors
///
/// Propagates failures from `source`.
pub fn random_alphanumeric(source: &dyn RandomSource, len: usize) -> Result<String, Error> {
    random_from_alphabet(source, len, ALPHANUMERIC)
}

/// Generate protocol-compatible numeric data.
///
/// # Errors
///
/// Propagates failures from `source`.
pub fn random_numeric(source: &dyn RandomSource, len: usize) -> Result<String, Error> {
    random_from_alphabet(source, len, NUMERIC)
}

fn random_from_alphabet(
    source: &dyn RandomSource,
    len: usize,
    alphabet: &[u8],
) -> Result<String, Error> {
    let mut random = vec![0_u8; len];
    source.fill_bytes(&mut random)?;
    let value = random
        .into_iter()
        .map(|byte| char::from(alphabet[usize::from(byte) % alphabet.len()]))
        .collect();
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::{FixedRandom, random_alphanumeric, random_numeric};

    #[test]
    fn fixed_source_makes_generation_reproducible() {
        let source = FixedRandom::new(vec![0, 1, 35, 36]).unwrap();
        assert_eq!(random_alphanumeric(&source, 6).unwrap(), "12Z112");
        assert_eq!(random_numeric(&source, 4).unwrap(), "6712");
    }
}
