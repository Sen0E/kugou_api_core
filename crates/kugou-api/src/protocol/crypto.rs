use aes::{Aes128, Aes192, Aes256};
use base64::Engine as _;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
use cbc::{Decryptor, Encryptor};
use rand_core::CryptoRngCore;
use rsa::{
    BigUint, Oaep, Pkcs1v15Encrypt, RsaPublicKey, pkcs8::DecodePublicKey, traits::PublicKeyParts,
};
use sha1::{Digest as _, Sha1};
use sha2::Sha256;

use crate::Error;

pub const STANDARD_RSA_PUBLIC_KEY_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDIAG7QOELSYoIJvTFJhMpe1s/gbjDJX51HBNnEl5HXqTW6lQ7LC8jr9fWZTwusknp+sVGzwd40MwP6U5yDE27M/X1+UR4tvOGOqp94TJtQ1EPnWGWXngpeIW5GxoQGao1rmYWAu6oi1z9XkChrsUdC6DJE5E221wf/4WLFxwAtRQIDAQAB\n-----END PUBLIC KEY-----\n";
pub const LITE_RSA_PUBLIC_KEY_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDECi0Np2UR87scwrvTr72L6oO01rBbbBPriSDFPxr3Z5syug0O24QyQO8bg27+0+4kBzTBTBOZ/WWU0WryL1JSXRTXLgFVxtzIY41Pe7lPOgsfTCn5kZcvKhYKJesKnnJDNr5/abvTGf+rHG3YRwsCHcQ08/q6ifSioBszvb3QiwIDAQAB\n-----END PUBLIC KEY-----\n";
pub const SIMULATE_RSA_PUBLIC_KEY_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAoW2+Ylo8ALePSQTP0xBF\nlFmEOHvBD9tS+s7DBlfKEu3RzzvZTaX1JtYbX4+AVUqj6ARz8IM+CKByqGFvbHN/\nW64XxNI+q7z36ajCL3VTJ2W5G9MCJitc6oGbire4NQfhaEq0nC+hxBWQvCbIFflA\n2ItrLUbSU7z1bHA/a+jlQm4OWvY+IKnTryOJTPuT1yNOVjbJ8wBLKy2DgQr9pPqW\nPmEQtGpR5IM9V8Kao6PaSdKYOWGbX3i2+RzIKhvZUxxtJwdVbqPlDPlW9h4/xIBc\n56Lgvr4aIl8nFtwbj4UJVUTFuGrs0tY9H/tXvZ22dUCKuGxW/gW7ZF+gXz6vHtYa\nrQIDAQAB\n-----END PUBLIC KEY-----\n";

#[must_use]
pub fn md5_hex(data: &[u8]) -> String {
    format!("{:x}", md5::compute(data))
}

#[must_use]
pub fn sha1_hex(data: &[u8]) -> String {
    hex::encode(Sha1::digest(data))
}

/// Encrypt bytes using the reference implementation's UTF-8 key/IV rules.
///
/// # Errors
///
/// Returns [`Error::Crypto`] for unsupported AES key/IV lengths.
pub fn aes_cbc_encrypt(data: &[u8], key: &str, iv: &str) -> Result<Vec<u8>, Error> {
    let mut buffer = vec![0_u8; data.len() + 16];
    buffer[..data.len()].copy_from_slice(data);
    let encrypted = match key.len() {
        16 => Encryptor::<Aes128>::new_from_slices(key.as_bytes(), iv.as_bytes())
            .map_err(|_| crypto_error("aes-cbc encrypt"))?
            .encrypt_padded_mut::<Pkcs7>(&mut buffer, data.len()),
        24 => Encryptor::<Aes192>::new_from_slices(key.as_bytes(), iv.as_bytes())
            .map_err(|_| crypto_error("aes-cbc encrypt"))?
            .encrypt_padded_mut::<Pkcs7>(&mut buffer, data.len()),
        32 => Encryptor::<Aes256>::new_from_slices(key.as_bytes(), iv.as_bytes())
            .map_err(|_| crypto_error("aes-cbc encrypt"))?
            .encrypt_padded_mut::<Pkcs7>(&mut buffer, data.len()),
        _ => return Err(crypto_error("aes-cbc encrypt")),
    }
    .map_err(|_| crypto_error("aes-cbc encrypt"))?;
    Ok(encrypted.to_vec())
}

/// Decrypt AES-CBC bytes and validate PKCS#7 padding.
///
/// # Errors
///
/// Returns [`Error::Crypto`] for invalid key/IV lengths, ciphertext, or padding.
pub fn aes_cbc_decrypt(data: &[u8], key: &str, iv: &str) -> Result<Vec<u8>, Error> {
    let mut buffer = data.to_vec();
    let decrypted = match key.len() {
        16 => Decryptor::<Aes128>::new_from_slices(key.as_bytes(), iv.as_bytes())
            .map_err(|_| crypto_error("aes-cbc decrypt"))?
            .decrypt_padded_mut::<Pkcs7>(&mut buffer),
        24 => Decryptor::<Aes192>::new_from_slices(key.as_bytes(), iv.as_bytes())
            .map_err(|_| crypto_error("aes-cbc decrypt"))?
            .decrypt_padded_mut::<Pkcs7>(&mut buffer),
        32 => Decryptor::<Aes256>::new_from_slices(key.as_bytes(), iv.as_bytes())
            .map_err(|_| crypto_error("aes-cbc decrypt"))?
            .decrypt_padded_mut::<Pkcs7>(&mut buffer),
        _ => return Err(crypto_error("aes-cbc decrypt")),
    }
    .map_err(|_| crypto_error("aes-cbc decrypt"))?;
    Ok(decrypted.to_vec())
}

/// Encrypt bytes and encode the ciphertext as lowercase hexadecimal.
///
/// # Errors
///
/// Returns [`Error::Crypto`] under the same conditions as [`aes_cbc_encrypt`].
pub fn aes_cbc_encrypt_hex(data: &[u8], key: &str, iv: &str) -> Result<String, Error> {
    aes_cbc_encrypt(data, key, iv).map(hex::encode)
}

/// Decode lowercase or uppercase hexadecimal and decrypt its ciphertext.
///
/// # Errors
///
/// Returns [`Error::Crypto`] for malformed hexadecimal or AES failures.
pub fn aes_cbc_decrypt_hex(data: &str, key: &str, iv: &str) -> Result<Vec<u8>, Error> {
    let bytes = hex::decode(data).map_err(|_| crypto_error("hex decode"))?;
    aes_cbc_decrypt(&bytes, key, iv)
}

/// Encrypt with the temporary-key convention used by login endpoints.
///
/// The temporary key is MD5-expanded to an AES-256 key and its final sixteen
/// characters are used as the IV. The ciphertext is lowercase hexadecimal.
///
/// # Errors
///
/// Returns [`Error::Crypto`] if AES encryption fails.
pub fn login_aes_encrypt(data: &[u8], temporary_key: &str) -> Result<String, Error> {
    let key = md5_hex(temporary_key.as_bytes());
    aes_cbc_encrypt_hex(data, &key, &key[16..])
}

/// Decrypt the temporary-key format used by successful login responses.
///
/// # Errors
///
/// Returns [`Error::Crypto`] for malformed ciphertext or invalid padding.
pub fn login_aes_decrypt(data: &str, temporary_key: &str) -> Result<Vec<u8>, Error> {
    let key = md5_hex(temporary_key.as_bytes());
    aes_cbc_decrypt_hex(data, &key, &key[16..])
}

/// Encrypt the base64 body format shared by device registration and playlist
/// mutation endpoints.
///
/// # Errors
///
/// Returns [`Error::Crypto`] if AES encryption fails.
pub fn playlist_aes_encrypt(data: &[u8], temporary_key: &str) -> Result<String, Error> {
    let digest = md5_hex(temporary_key.as_bytes());
    let encrypted = aes_cbc_encrypt(data, &digest[..16], &digest[16..])?;
    Ok(base64::engine::general_purpose::STANDARD.encode(encrypted))
}

/// Decrypt a raw ciphertext response in the playlist/device format.
///
/// # Errors
///
/// Returns [`Error::Crypto`] for malformed ciphertext or invalid padding.
pub fn playlist_aes_decrypt(data: &[u8], temporary_key: &str) -> Result<Vec<u8>, Error> {
    let digest = md5_hex(temporary_key.as_bytes());
    aes_cbc_decrypt(data, &digest[..16], &digest[16..])
}

/// Apply the reference implementation's raw RSA operation.
///
/// Input is right-padded with zero bytes to the modulus size before modular
/// exponentiation. Output is always left-padded to the modulus size.
///
/// # Errors
///
/// Returns [`Error::Crypto`] for an invalid key or oversized input.
pub fn rsa_raw_encrypt(data: &[u8], public_key_pem: &str) -> Result<Vec<u8>, Error> {
    let key = parse_public_key(public_key_pem, "raw RSA encrypt")?;
    let key_size = key.size();
    if data.len() > key_size {
        return Err(crypto_error("raw RSA encrypt"));
    }
    let mut padded = vec![0_u8; key_size];
    padded[..data.len()].copy_from_slice(data);
    let message = BigUint::from_bytes_be(&padded);
    let encrypted = message.modpow(key.e(), key.n()).to_bytes_be();
    left_pad(encrypted, key_size, "raw RSA encrypt")
}

/// Encrypt using RSAES-PKCS1-v1_5 and an injected secure random source.
///
/// # Errors
///
/// Returns [`Error::Crypto`] for invalid keys, oversized input, or RNG failure.
pub fn rsa_pkcs1v15_encrypt<R: CryptoRngCore>(
    random: &mut R,
    data: &[u8],
    public_key_pem: &str,
) -> Result<Vec<u8>, Error> {
    parse_public_key(public_key_pem, "RSA PKCS#1 v1.5 encrypt")?
        .encrypt(random, Pkcs1v15Encrypt, data)
        .map_err(|_| crypto_error("RSA PKCS#1 v1.5 encrypt"))
}

/// Encrypt using RSA-OAEP with SHA-256 for both OAEP and MGF1.
///
/// # Errors
///
/// Returns [`Error::Crypto`] for invalid keys, oversized input, or RNG failure.
pub fn rsa_oaep_sha256_encrypt<R: CryptoRngCore>(
    random: &mut R,
    data: &[u8],
    public_key_pem: &str,
) -> Result<Vec<u8>, Error> {
    parse_public_key(public_key_pem, "RSA OAEP-SHA256 encrypt")?
        .encrypt(random, Oaep::new::<Sha256>(), data)
        .map_err(|_| crypto_error("RSA OAEP-SHA256 encrypt"))
}

fn parse_public_key(pem: &str, operation: &str) -> Result<RsaPublicKey, Error> {
    use base64::Engine as _;

    // The pinned reference stores some PEM bodies on one 216-character line.
    // `pem-rfc7468` correctly rejects that non-canonical wrapping, so normalize
    // the armor and parse its DER payload explicitly.
    let encoded = pem
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect::<String>();
    let der = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| crypto_error(operation))?;
    RsaPublicKey::from_public_key_der(&der).map_err(|error| Error::Crypto {
        operation: format!("{operation}: {error}"),
    })
}

fn left_pad(mut value: Vec<u8>, len: usize, operation: &str) -> Result<Vec<u8>, Error> {
    if value.len() > len {
        return Err(crypto_error(operation));
    }
    if value.len() < len {
        let mut padded = vec![0_u8; len - value.len()];
        padded.append(&mut value);
        Ok(padded)
    } else {
        Ok(value)
    }
}

fn crypto_error(operation: &str) -> Error {
    Error::Crypto {
        operation: operation.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{aes_cbc_decrypt, aes_cbc_encrypt, md5_hex, sha1_hex};

    #[test]
    fn hashes_known_vector() {
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn aes_round_trip() {
        let key = "0123456789abcdef0123456789abcdef";
        let iv = "abcdef9876543210";
        let encrypted = aes_cbc_encrypt("海阔天空".as_bytes(), key, iv).unwrap();
        assert_eq!(
            aes_cbc_decrypt(&encrypted, key, iv).unwrap(),
            "海阔天空".as_bytes()
        );
    }
}
