#!/usr/bin/env node

// Generates deterministic, sanitized compatibility vectors from the pinned JS
// implementation. It does not make network requests.
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');

const root = path.resolve(__dirname, '../..');
const reference = path.join(root, ' 参考/KuGouMusicApi-1.6.0');
const forge = require(path.join(reference, 'node_modules/node-forge'));
const helper = require(path.join(reference, 'util/helper'));
const crypto = require(path.join(reference, 'util/crypto'));
const util = require(path.join(reference, 'util/util'));

const params = {
  z: '最后',
  a: 1,
  bool: true,
  nested: { b: 2, a: '值' },
  list: ['x', 2],
  nil: null,
};
const primitiveParams = { z: '最后', a: 1, bool: true };
const binaryBody = Buffer.from([0, 255, 16, 128, 65]);
const textBody = Buffer.from('{"hello":"世界"}', 'utf8');

function signatures(platform) {
  process.env.platform = platform;
  const isLite = platform === 'lite';
  return {
    android_text: helper.signatureAndroidParams(params, textBody.toString('utf8')),
    android_binary: helper.signatureAndroidParams(params, binaryBody),
    web: helper.signatureWebParams(primitiveParams),
    register: helper.signatureRegisterParams(primitiveParams),
    sign_params: helper.signParams(primitiveParams, textBody.toString('utf8')),
    sign_key: helper.signKey('ABCDEF012345', '12345678901234567890', 42, isLite ? 3116 : 1005),
    sign_cloud_key: helper.signCloudKey('ABCDEF012345', 'pid-123'),
    sign_params_key: helper.signParamsKey('fixture-data', isLite ? 3116 : 1005, isLite ? 11440 : 20489),
  };
}

const aes = {
  plaintext: '{"message":"海阔天空","count":2}',
  key: '0123456789abcdef0123456789abcdef',
  iv: 'abcdef9876543210',
};
aes.ciphertext_hex = crypto.cryptoAesEncrypt(aes.plaintext, { key: aes.key, iv: aes.iv });

const playlistKey = 'abc123';
const playlistDigest = crypto.cryptoMd5(playlistKey);
const playlist = {
  plaintext: 'playlist-兼容',
  temporary_key: playlistKey,
};
playlist.ciphertext_base64 = Buffer.from(
  crypto.cryptoAesEncrypt(playlist.plaintext, {
    key: playlistDigest.substring(0, 16),
    iv: playlistDigest.substring(16, 32),
  }),
  'hex',
).toString('base64');

const lyrics = '[id:fixture]\n[00:00.00]海阔天空\n';
const xorKey = Buffer.from([64, 71, 97, 119, 94, 50, 116, 71, 81, 54, 49, 45, 206, 210, 110, 105]);
const compressed = zlib.deflateSync(Buffer.from(lyrics, 'utf8'));
const encrypted = Buffer.from(compressed.map((byte, index) => byte ^ xorKey[index % xorKey.length]));
const krcBase64 = Buffer.concat([Buffer.from('krc1'), encrypted]).toString('base64');

const simulatePublicKey = `-----BEGIN PUBLIC KEY-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAoW2+Ylo8ALePSQTP0xBF\nlFmEOHvBD9tS+s7DBlfKEu3RzzvZTaX1JtYbX4+AVUqj6ARz8IM+CKByqGFvbHN/\nW64XxNI+q7z36ajCL3VTJ2W5G9MCJitc6oGbire4NQfhaEq0nC+hxBWQvCbIFflA\n2ItrLUbSU7z1bHA/a+jlQm4OWvY+IKnTryOJTPuT1yNOVjbJ8wBLKy2DgQr9pPqW\nPmEQtGpR5IM9V8Kao6PaSdKYOWGbX3i2+RzIKhvZUxxtJwdVbqPlDPlW9h4/xIBc\n56Lgvr4aIl8nFtwbj4UJVUTFuGrs0tY9H/tXvZ22dUCKuGxW/gW7ZF+gXz6vHtYa\nrQIDAQAB\n-----END PUBLIC KEY-----`;

function withFixedForgeRandom(callback) {
  const originalSync = forge.random.getBytesSync;
  const original = forge.random.getBytes;
  let cursor = 0;
  const take = (count) => {
    let bytes = '';
    for (let index = 0; index < count; index += 1) {
      bytes += String.fromCharCode((cursor % 251) + 1);
      cursor += 1;
    }
    return bytes;
  };
  forge.random.getBytesSync = take;
  forge.random.getBytes = take;
  try {
    return callback();
  } finally {
    forge.random.getBytesSync = originalSync;
    forge.random.getBytes = original;
  }
}

function rsaVectors(platform) {
  process.env.platform = platform;
  const publicKeyPem = platform === 'lite' ? crypto.publicLiteRasKey : crypto.publicRasKey;
  const rawPlaintext = Buffer.from('{"key":"fixed-aes-key"}', 'utf8');
  const pkcsPlaintext = Buffer.from('{"uid":"42","aes":"abc123"}', 'utf8');
  const raw = crypto.cryptoRSAEncrypt(rawPlaintext, publicKeyPem);
  const pkcs = withFixedForgeRandom(() => {
    const key = forge.pki.publicKeyFromPem(publicKeyPem);
    return forge.util.bytesToHex(key.encrypt(pkcsPlaintext.toString('binary'), 'RSAES-PKCS1-V1_5'));
  });
  return {
    raw_plaintext_utf8: rawPlaintext.toString('utf8'),
    raw_ciphertext_hex: raw,
    pkcs1v15_plaintext_utf8: pkcsPlaintext.toString('utf8'),
    pkcs1v15_ciphertext_hex: pkcs,
  };
}

const oaepPlaintext = 'fixed-aes-key01';
const oaepCiphertext = withFixedForgeRandom(() => {
  const key = forge.pki.publicKeyFromPem(simulatePublicKey);
  return key.encrypt(oaepPlaintext, 'RSA-OAEP', {
    md: forge.md.sha256.create(),
    mgf1: { md: forge.md.sha256.create() },
  });
});

const fixture = {
  source: 'KuGouMusicApi-1.6.0',
  params,
  primitive_params: primitiveParams,
  text_body_utf8: textBody.toString('utf8'),
  binary_body_base64: binaryBody.toString('base64'),
  md5_utf8: crypto.cryptoMd5('海阔天空'),
  sha1_utf8: crypto.cryptoSha1('海阔天空'),
  mid: util.calculateMid('550e8400-e29b-41d4-a716-446655440000'),
  standard: signatures('standard'),
  lite: signatures('lite'),
  aes,
  playlist,
  krc: { encoded_base64: krcBase64, decoded_utf8: util.decodeLyrics(krcBase64) },
  rsa: {
    standard: rsaVectors('standard'),
    lite: rsaVectors('lite'),
    oaep_sha256_plaintext_utf8: oaepPlaintext,
    oaep_sha256_ciphertext_base64: forge.util.encode64(oaepCiphertext),
  },
};

const serialized = `${JSON.stringify(fixture, null, 2)}\n`;
if (process.argv.includes('--write')) {
  const destination = path.join(root, 'tests/fixtures/protocol.json');
  fs.mkdirSync(path.dirname(destination), { recursive: true });
  fs.writeFileSync(destination, serialized);
  console.log(`wrote ${destination}`);
} else {
  process.stdout.write(serialized);
}
