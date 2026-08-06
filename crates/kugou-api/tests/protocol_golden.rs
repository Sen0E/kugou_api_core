use base64::Engine as _;
use kugou_api::{
    Platform,
    protocol::{crypto, krc, mid, signature},
};
use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Deserialize)]
struct Fixture {
    params: Map<String, Value>,
    primitive_params: Map<String, Value>,
    text_body_utf8: String,
    binary_body_base64: String,
    md5_utf8: String,
    sha1_utf8: String,
    mid: String,
    standard: Signatures,
    lite: Signatures,
    aes: AesFixture,
    playlist: PlaylistFixture,
    krc: KrcFixture,
    rsa: RsaFixture,
}

#[derive(Deserialize)]
struct Signatures {
    android_text: String,
    android_binary: String,
    web: String,
    register: String,
    sign_params: String,
    sign_key: String,
    sign_cloud_key: String,
    sign_params_key: String,
}

#[derive(Deserialize)]
struct AesFixture {
    plaintext: String,
    key: String,
    iv: String,
    ciphertext_hex: String,
}

#[derive(Deserialize)]
struct PlaylistFixture {
    plaintext: String,
    temporary_key: String,
    ciphertext_base64: String,
}

#[derive(Deserialize)]
struct KrcFixture {
    encoded_base64: String,
    decoded_utf8: String,
}

#[derive(Deserialize)]
struct RsaFixture {
    standard: RsaPlatformFixture,
    lite: RsaPlatformFixture,
    oaep_sha256_plaintext_utf8: String,
    oaep_sha256_ciphertext_base64: String,
}

#[derive(Deserialize)]
struct RsaPlatformFixture {
    raw_plaintext_utf8: String,
    raw_ciphertext_hex: String,
    pkcs1v15_plaintext_utf8: String,
    pkcs1v15_ciphertext_hex: String,
}

struct FixedRandom {
    cursor: usize,
}

impl FixedRandom {
    const fn new() -> Self {
        Self { cursor: 0 }
    }
}

impl rand_core::RngCore for FixedRandom {
    fn next_u32(&mut self) -> u32 {
        let mut bytes = [0_u8; 4];
        self.fill_bytes(&mut bytes);
        u32::from_le_bytes(bytes)
    }

    fn next_u64(&mut self) -> u64 {
        let mut bytes = [0_u8; 8];
        self.fill_bytes(&mut bytes);
        u64::from_le_bytes(bytes)
    }

    fn fill_bytes(&mut self, destination: &mut [u8]) {
        for byte in destination {
            *byte = u8::try_from((self.cursor % 251) + 1).unwrap();
            self.cursor += 1;
        }
    }

    fn try_fill_bytes(&mut self, destination: &mut [u8]) -> Result<(), rand_core::Error> {
        self.fill_bytes(destination);
        Ok(())
    }
}

impl rand_core::CryptoRng for FixedRandom {}

fn fixture() -> Fixture {
    serde_json::from_str(include_str!("../../../tests/fixtures/protocol.json")).unwrap()
}

#[test]
fn hashes_and_mid_match_javascript() {
    let fixture = fixture();
    assert_eq!(crypto::md5_hex("海阔天空".as_bytes()), fixture.md5_utf8);
    assert_eq!(crypto::sha1_hex("海阔天空".as_bytes()), fixture.sha1_utf8);
    assert_eq!(
        mid::calculate("550e8400-e29b-41d4-a716-446655440000"),
        fixture.mid
    );
}

#[test]
fn all_signatures_match_javascript() {
    let fixture = fixture();
    let binary = base64::engine::general_purpose::STANDARD
        .decode(&fixture.binary_body_base64)
        .unwrap();
    assert_signatures(
        Platform::Standard,
        &fixture,
        &fixture.standard,
        &binary,
        1005,
        20489,
    );
    assert_signatures(
        Platform::Lite,
        &fixture,
        &fixture.lite,
        &binary,
        3116,
        11440,
    );
}

fn assert_signatures(
    platform: Platform,
    fixture: &Fixture,
    expected: &Signatures,
    binary: &[u8],
    app_id: u32,
    client_version: u32,
) {
    assert_eq!(
        signature::android(
            platform,
            &fixture.params,
            Some(fixture.text_body_utf8.as_bytes())
        ),
        expected.android_text
    );
    assert_eq!(
        signature::android(platform, &fixture.params, Some(binary)),
        expected.android_binary
    );
    assert_eq!(signature::web(&fixture.primitive_params), expected.web);
    assert_eq!(
        signature::register(&fixture.primitive_params),
        expected.register
    );
    assert_eq!(
        signature::sign_params(
            &fixture.primitive_params,
            Some(fixture.text_body_utf8.as_bytes())
        ),
        expected.sign_params
    );
    assert_eq!(
        signature::sign_key(platform, "ABCDEF012345", "12345678901234567890", 42, app_id),
        expected.sign_key
    );
    assert_eq!(
        signature::sign_cloud_key("ABCDEF012345", "pid-123"),
        expected.sign_cloud_key
    );
    assert_eq!(
        signature::sign_params_key(platform, "fixture-data", app_id, client_version),
        expected.sign_params_key
    );
}

#[test]
fn aes_variants_match_javascript() {
    let fixture = fixture();
    assert_eq!(
        crypto::aes_cbc_encrypt_hex(
            fixture.aes.plaintext.as_bytes(),
            &fixture.aes.key,
            &fixture.aes.iv
        )
        .unwrap(),
        fixture.aes.ciphertext_hex
    );
    assert_eq!(
        crypto::aes_cbc_decrypt_hex(
            &fixture.aes.ciphertext_hex,
            &fixture.aes.key,
            &fixture.aes.iv
        )
        .unwrap(),
        fixture.aes.plaintext.as_bytes()
    );

    let digest = crypto::md5_hex(fixture.playlist.temporary_key.as_bytes());
    let encrypted = crypto::aes_cbc_encrypt(
        fixture.playlist.plaintext.as_bytes(),
        &digest[..16],
        &digest[16..],
    )
    .unwrap();
    assert_eq!(
        base64::engine::general_purpose::STANDARD.encode(encrypted),
        fixture.playlist.ciphertext_base64
    );
}

#[test]
fn krc_matches_javascript() {
    let fixture = fixture();
    assert_eq!(
        krc::decode_base64(&fixture.krc.encoded_base64).unwrap(),
        fixture.krc.decoded_utf8
    );
}

#[test]
fn rsa_variants_match_javascript() {
    use crypto::{
        LITE_RSA_PUBLIC_KEY_PEM, SIMULATE_RSA_PUBLIC_KEY_PEM, STANDARD_RSA_PUBLIC_KEY_PEM,
    };

    let fixture = fixture();
    assert_rsa_platform(&fixture.rsa.standard, STANDARD_RSA_PUBLIC_KEY_PEM);
    assert_rsa_platform(&fixture.rsa.lite, LITE_RSA_PUBLIC_KEY_PEM);

    let mut random = FixedRandom::new();
    let encrypted = crypto::rsa_oaep_sha256_encrypt(
        &mut random,
        fixture.rsa.oaep_sha256_plaintext_utf8.as_bytes(),
        SIMULATE_RSA_PUBLIC_KEY_PEM,
    )
    .unwrap();
    assert_eq!(
        base64::engine::general_purpose::STANDARD.encode(encrypted),
        fixture.rsa.oaep_sha256_ciphertext_base64
    );
}

fn assert_rsa_platform(fixture: &RsaPlatformFixture, public_key_pem: &str) {
    assert_eq!(
        hex::encode(
            crypto::rsa_raw_encrypt(fixture.raw_plaintext_utf8.as_bytes(), public_key_pem).unwrap()
        ),
        fixture.raw_ciphertext_hex
    );

    let mut random = FixedRandom::new();
    assert_eq!(
        hex::encode(
            crypto::rsa_pkcs1v15_encrypt(
                &mut random,
                fixture.pkcs1v15_plaintext_utf8.as_bytes(),
                public_key_pem,
            )
            .unwrap()
        ),
        fixture.pkcs1v15_ciphertext_hex
    );
}
