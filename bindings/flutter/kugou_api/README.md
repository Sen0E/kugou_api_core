# kugou_api

Flutter/Dart FFI package for the Rust `kugou-api` client. The package uses
Flutter Native Assets to build and bundle `crates/kugou-ffi` automatically.

## Requirements

- Flutter 3.38 or newer, or Dart 3.10 or newer;
- Rust 1.97.1. Linux x64 host builds can use a matching system `rustc`/`cargo`;
  cross-platform builds use rustup and the targets listed in
  `crates/kugou-ffi/rust-toolchain.toml`;
- Android builds require NDK 27 or newer;
- iOS builds require Xcode and must run on macOS.

Web is not supported because this package calls a native C ABI.

## Use

```dart
import 'package:kugou_api/kugou_api.dart';

final client = KugouClient.create(
  config: const KugouClientConfig(),
);

try {
  final response = await client.search(keywords: '海阔天空');
  final songs = response.listAt(const ['data', 'lists']) ?? const [];
  for (final song in songs) {
    final id = song.stringAt(const ['ID']);
    final name = song.stringAt(const ['SongName']);
    print('$id: $name');
  }
} finally {
  await client.close();
}
```

The default song search uses KuGou's anonymous Web search endpoint. Callers set
only `keywords`, `page`, and `pageSize`; fixed Web parameters and transport
details stay inside the Rust core. Endpoint bodies remain complete upstream
JSON rather than per-endpoint data models. Use the generic `valueAt`,
`stringAt`, `intAt`, `doubleAt`, `boolAt`, `mapAt`, and `listAt` helpers to read
only the fields an application needs.

Use `startCallRaw` when the request must be cancellable. A `KugouRequest`
contains both the result future and `cancel()`.

Only the compile-time `KugouEndpoint` values can be called. The package does
not accept arbitrary URLs. Online availability is not covered by the default
tests; currently registered endpoints also include `register_dev`,
`captcha_sent`, `login_cellphone`, `login_token`, `login_device`, `user_detail`,
`user_vip_detail`, and `user_playlist`.

QR login keeps credentials out of application request parameters:

```dart
final qr = await client.loginQrKey();
final key = qr.stringAt(const ['data', 'qrcode']);
final imageDataUrl = qr.stringAt(const ['data', 'qrcode_img']);

final state = await client.loginQrCheck(key: key!);
if (state.intAt(const ['data', 'status']) == 4) {
  // token and userid are already merged into client.exportSession().
  final vip = await client.userVipDetail();
  final playlists = await client.userPlaylist(page: 1, pageSize: 30);
}
```

QR states are `0` expired, `1` waiting, `2` awaiting confirmation, and `4`
authorized. Do not print the successful response or exported Session because it
contains credentials.

SMS login and authenticated profile calls use the same Client instance:

```dart
await client.registerDev();
await client.captchaSent(mobile: '13800138000'); // Sends a real SMS.
await client.loginCellphone(mobile: '13800138000', code: '123456');

final profile = await client.userDetail();
final devices = await client.loginDevice();
await client.loginToken(); // Refreshes and replaces Session credentials.
```

Encrypted login fields are decrypted inside Rust. Successful token/user ID,
device `dfid`, and related login cookies are merged into `exportSession()`;
applications do not need to parse or maintain those values manually.

## Development

```sh
dart pub get
dart run ffigen --config ffigen.yaml
dart format --output=none --set-exit-if-changed .
dart analyze --fatal-infos
dart test

cd example
flutter build linux
```

Opt-in live diagnostics (they send real upstream requests) are available with
`dart run tool/live_server_now.dart` and
`dart run tool/live_search.dart 海阔天空`. QR diagnostics are available with
`dart run tool/live_qr_login.dart --image /tmp/kugou-login.png --wait` and
`dart run tool/live_qr_login.dart --check <key>`.

On systems where libclang cannot discover its builtin headers, pass its
resource directory while regenerating, for example
`--compiler-opts '-I/usr/lib/clang/22/include'`.
