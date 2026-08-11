# kugou-api

KuGouMusicApi 1.6.0 的跨平台 Rust 库重写。当前仓库已经具备可测试的协议核心、异步 HTTP Client、动态兼容入口，以及首批搜索、歌词、服务时间和二维码登录端点。

项目仍处于开发阶段。协议端点以离线差分测试为基础；公开 Web 搜索和
`server_now` 另已在 Linux 完成在线验证。

## 当前状态

| 能力 | 状态 |
|---|---|
| Standard / Lite 独立配置 | 已实现 |
| 多实例 `Client` 与可导入导出的 `Session` | 已实现 |
| MD5、SHA-1、AES-CBC、RSA、KRC、MID | JS 差分通过 |
| Android / Web / Register 与辅助签名 | JS 差分通过 |
| 纯函数式请求构造 | JS 差分通过 |
| rustls HTTP transport、超时和代理 | 已实现 |
| `server_now`、匿名 Web `search`、二维码登录 key/check | Linux 在线验证通过 |
| `lyric` | 离线 parity-tested |
| C ABI：client/call/session/cancel/free | Linux C harness 通过 |
| Flutter FFI package + Linux example | 已实现，Linux 构建与 FFI 测试通过 |
| Windows、Android、iOS 打包 | 构建配置已接入，尚未真机验证 |
| 在线 smoke test | 手动 opt-in 工具可用 |

详细状态见 [兼容性说明](docs/compatibility.md) 和 [168 项接口清单](docs/endpoint-inventory.md)。完整路线图与设计依据见 [Rust 重写开发指南](RUST_REWRITE_DEVELOPMENT_GUIDE.md)。

## 架构

```text
应用 / 未来的语言绑定
          │
          ▼
  kugou-api::Client
          │
          ├── EndpointId 注册表与请求便利方法
          ├── Session / Cookie 状态
          ├── PreparedRequest 请求构造
          ├── 签名、加密、KRC 后处理
          └── Transport trait
                    │
                    ├── ReqwestTransport（生产）
                    └── MockTransport（离线测试）
```

Workspace 包含：

- `crates/kugou-api`：唯一业务与协议实现，不依赖 Flutter、JNI 或 Swift；
- `crates/kugou-ffi`：稳定的 JSON C ABI，提供 Client、异步调用、取消和内存释放；
- `bindings/flutter/kugou_api`：Native Assets Flutter/Dart FFI package 与示例；
- `crates/xtask`：接口清单等仓库自动化任务；
- `tests/fixtures`：脱敏、可重复生成的 JS/Rust golden vectors；
- ` 参考/KuGouMusicApi-1.6.0`：只读兼容参考，不进入发行库。

依赖方向只能由绑定层指向 `kugou-api`。端点只能通过编译期登记的 `EndpointId` 调用，`call_raw` 不接受任意 URL。

## 环境要求

- Rust 1.85 或更新版本；
- 默认只构建 Rust 代码时不需要 Node.js；
- 重新生成 JavaScript parity fixture 时需要 Node.js 和参考项目依赖。

HTTP 客户端使用 `reqwest + rustls`，没有 OpenSSL 运行时依赖。默认整体请求超时为 30 秒。

## 快速开始

在 Rust 项目中通过 path dependency 使用当前开发版本：

```toml
[dependencies]
kugou-api = { path = "../kugou_api_core/crates/kugou-api" }
serde_json = "1"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

### 搜索

```rust,no_run
use kugou_api::{Client, ClientConfig, SearchRequest};

#[tokio::main]
async fn main() -> Result<(), kugou_api::Error> {
    let client = Client::new(ClientConfig::default(), None)?;

    let mut request = SearchRequest::new("海阔天空");
    request.page = 1;
    request.page_size = 30;

    let response = client.search(request).await?;
    println!("upstream status: {}", response.upstream_status);
    println!("{}", response.body);
    Ok(())
}
```

`Client::new(..., None)` 会为该实例生成匿名设备状态。不同账号或 Standard/Lite 配置应分别创建不同的 Client。

### 获取和解码歌词

```rust,no_run
use kugou_api::{Client, ClientConfig, LyricRequest};

async fn fetch_lyric() -> Result<(), kugou_api::Error> {
    let client = Client::new(ClientConfig::default(), None)?;
    let request = LyricRequest::new("lyric-id", "access-key");
    let response = client.lyric(request).await?;

    if let Some(decoded) = response.body["decodeContent"].as_str() {
        println!("{decoded}");
    }
    Ok(())
}
```

默认按 KRC 处理并解码；也可以修改 `format`、`client` 和 `decode` 字段。LRC 或非零 `contenttype` 使用 base64 + UTF-8 解码，KRC 使用循环 XOR + zlib 解码。

### 动态兼容入口

```rust,no_run
use kugou_api::{Client, ClientConfig, EndpointId};
use serde_json::json;

async fn raw_search() -> Result<(), kugou_api::Error> {
    let client = Client::new(ClientConfig::default(), None)?;
    let response = client
        .call_raw(
            EndpointId::Search,
            json!({
                "keywords": "海阔天空",
                "page": 1,
                "pagesize": 30
            }),
        )
        .await?;
    println!("{}", response.body);
    Ok(())
}
```

当前登记的 Endpoint：

- `EndpointId::ServerNow` / `"server_now"`
- `EndpointId::Search` / `"search"`
- `EndpointId::Lyric` / `"lyric"`
- `EndpointId::LoginQrKey` / `"login_qr_key"`
- `EndpointId::LoginQrCheck` / `"login_qr_check"`
- `EndpointId::RegisterDev` / `"register_dev"`
- `EndpointId::CaptchaSent` / `"captcha_sent"`
- `EndpointId::LoginCellphone` / `"login_cellphone"`
- `EndpointId::LoginToken` / `"login_token"`
- `EndpointId::LoginDevice` / `"login_device"`
- `EndpointId::UserDetail` / `"user_detail"`
- `EndpointId::UserVipDetail` / `"user_vip_detail"`
- `EndpointId::UserPlaylist` / `"user_playlist"`

任意 URL 或未登记名称会返回 `Error::UnsupportedEndpoint`，不会把库变成开放式签名代理。

## Platform 与 Session

Lite 客户端示例：

```rust,no_run
use kugou_api::{Client, ClientConfig, Platform, Session};

fn restore_lite_client(saved_session: Session) -> Result<Session, kugou_api::Error> {
    let config = ClientConfig {
        platform: Platform::Lite,
        ..ClientConfig::default()
    };
    let client = Client::new(config, Some(saved_session))?;
    Ok(client.session_snapshot())
}
```

`Session` 支持 serde 序列化，响应中的 token、userid、dfid 和设备 Cookie 会合并回当前 Client。它的 `Debug` 实现会隐藏 token、MID、GUID、dfid、WebGL 和额外 Cookie。

二维码登录使用 `client.login_qr_key()` 获取二维码数据，再轮询
`client.login_qr_check(LoginQrCheckRequest::new(key))`。当返回的
`data.status == 4` 时，token 和 userid 会自动写入当前 Client Session。
此后可直接调用 `client.user_vip_detail()` 或
`client.user_playlist(UserPlaylistRequest::default())`，无需再次传递凭据。

手机号链路先调用 `captcha_sent` 发送验证码，再调用 `login_cellphone`。
成功响应中的加密 `secu_params` 会由核心解密，token、userid、t1 与 VIP
字段会自动合并进 Session。已有登录态可使用 `login_token()` 刷新，随后
直接调用 `user_detail()`、`login_device()` 等认证接口。`register_dev` 会
保存服务端返回的 `dfid`。发送短信是真实的外部操作，默认测试不会调用它。

库不负责持久化凭据。移动端宿主应使用 Android Keystore、iOS Keychain 或等价安全存储，不要把 Session 写入普通日志或明文配置。

## 响应与错误

成功结果使用：

```rust
pub struct ApiResponse<T> {
    pub upstream_status: u16,
    pub body: T,
    pub set_cookies: Vec<String>,
    pub ssa_code: Option<String>,
    pub request_id: Option<String>,
}
```

核心不会把业务失败伪装成 HTTP 502。错误会区分参数错误、transport、timeout、decode、crypto、上游业务失败和 `VerificationRequired`。SSA challenge 只返回给宿主处理；库不会模拟或绕过验证码。

Rust future 被丢弃时，底层请求 future 同时取消。C ABI/Flutter 层将这一语义映射为显式 request handle。

## Flutter / Dart

Flutter package 位于 [`bindings/flutter/kugou_api`](bindings/flutter/kugou_api)，使用
Flutter 3.38+ 推荐的 Native Assets build hook 自动构建并打包 Rust 动态库/静态库：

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

`startCallRaw` 返回带 `cancel()` 的 `KugouRequest`，适合页面销毁时取消请求。
默认歌曲搜索使用可匿名访问的 Web 搜索端点。调用者只传 `keywords`、`page`、
`pageSize`；`userid=-1`、`platform=WebFilter` 等固定字段由 Rust 内部管理。
所有端点保留完整上游 JSON，不为不稳定且差异较大的响应建立业务数据模型。
Flutter 可通过通用的 `valueAt`、`stringAt`、`intAt`、`mapAt`、`listAt` 等方法
只读取需要的字段。
Flutter package 的工具链与目标列表固定在 `crates/kugou-ffi/rust-toolchain.toml`。
Linux x64 本机构建也支持版本匹配的系统 `rustc`/`cargo`；交叉编译仍使用 rustup。
当前已经通过 Dart FFI 测试和 Linux Flutter App 构建，Windows、Android、iOS 仍需
在对应环境做加载验证。

## C ABI

公开头文件位于 [`include/kugou_api.h`](include/kugou_api.h)。Linux 构建会产生 `libkugou_ffi.so`，Windows 对应 `kugou_ffi.dll`，Apple 平台后续使用 `staticlib` 产物打包。

```sh
cargo build --release --package kugou-ffi
```

### 配置与创建 Client

`kg_client_new` 接收 UTF-8 JSON：

```json
{
  "platform": "standard",
  "timeout_ms": 30000,
  "proxy": null,
  "user_agent": null,
  "session": null
}
```

所有字段都可以省略；`platform` 省略时为 `standard`。`session` 的 JSON 字段与 Rust `Session` 一致。

```c
#include "kugou_api.h"
#include <string.h>

static kg_bytes_view_t kg_view(const char *text) {
  kg_bytes_view_t view = {(const uint8_t *)text, strlen(text)};
  return view;
}

kg_client_t *client = NULL;
kg_owned_bytes_t error = {0};
int32_t status = kg_client_new(kg_view("{\"platform\":\"standard\"}"),
                               &client, &error);
if (status != KG_STATUS_OK) {
  /* error.ptr/error.len 是 UTF-8 JSON；复制或读取后必须释放。 */
  kg_owned_bytes_free(error);
}
```

### 异步调用和取消

```c
static void on_complete(kg_request_id_t request_id, int32_t status,
                        kg_bytes_view_t payload, void *user_data) {
  /* payload 只在本次回调返回前有效，需要长期保存时必须复制。 */
  /* 回调运行在 Rust worker thread，不能直接操作 UI。 */
}

kg_request_id_t request_id = kg_client_call(
    client,
    kg_view("search"),
    kg_view("{\"keywords\":\"海阔天空\",\"page\":1}"),
    on_complete,
    NULL);

if (request_id != 0) {
  /* 不再需要结果时可从任意宿主线程取消。 */
  kg_request_cancel(client, request_id);
}

kg_client_free(client);
```

非零 request ID 保证产生一次 completion，包括参数错误、未登记 Endpoint 和取消。返回零表示调用未被调度，例如 Client 已释放、callback 为空或运行时创建失败。

对于 Dart 等把跨线程 callback 异步投递到运行时的宿主，应使用
`kg_client_call_owned`。它把 payload 所有权转移给宿主，处理后必须调用
`kg_owned_bytes_free`。`kg_client_export_session` 用于导出最新合并的 Session JSON。

### C ABI 内存和线程规则

- `kg_client_t *` 是注册表生成的不透明值，Rust 不会解引用宿主传回的地址；
- `kg_client_free`、`kg_request_cancel` 和 `kg_owned_bytes_free` 均可重复调用；
- `kg_owned_bytes_t.capacity` 是分配令牌，调用方不得修改或当作实际 buffer capacity 使用；
- `kg_client_new` 的 `out_error` 由 Rust 分配，只能通过 `kg_owned_bytes_free` 释放；
- completion 的 payload 是借用视图，回调返回后立即失效，且不能调用 `kg_owned_bytes_free`；
- owned completion 和 Session export 的 payload 在宿主调用 `kg_owned_bytes_free` 前保持有效；
- completion 可能在任意 Rust worker thread 上执行，UI 框架必须自行切换至主线程；
- Rust 在调用 completion 时不持有 Client 或请求表 mutex，允许宿主重入 cancel/free；
- 释放 Client 会取消其所有未完成请求；已经完成或未知的 request ID 会被安全忽略；
- 每个同步入口及异步任务都隔离 Rust panic；宿主 callback 不得让异常/unwind 穿过 C 边界。

稳定错误码包括：

| 错误码 | 含义 |
|---:|---|
| `0` | 成功 |
| `-1` | 参数或 JSON 无效 |
| `-2` | 网络 transport 失败 |
| `-3` | 超时 |
| `-4` | 已取消 |
| `-5` | 响应解码失败 |
| `-6` | 协议密码操作失败 |
| `-7` | 上游 HTTP 或业务失败 |
| `-8` | 需要宿主完成验证 |
| `-9` | Endpoint 未登记 |
| `-127` | 内部错误或已隔离的 panic |

成功 payload 是 `ApiResponse<serde_json::Value>` 的 JSON；失败 payload 至少包含 `kind` 和脱敏后的 `message`。

Linux C harness 会以 `-Wall -Wextra -Werror` 编译并动态加载真实库：

```sh
bash tests/ffi/run-linux.sh
```

## 自定义 Transport 与离线测试

业务 Client 依赖公开的异步 `Transport` trait，不直接依赖具体网络请求。测试或特殊平台可以注入自己的实现：

```rust,ignore
let client = Client::with_transport_and_clock(
    config,
    session,
    Arc::new(MyTransport::new()),
    Arc::new(MyClock::new()),
);
```

`PreparedRequest` 已包含最终 method、URL、headers 和复用的原始 body bytes，适合断言签名与请求字节，不需要访问公网。

## 开发与验证

常规检查：

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask inventory
```

默认测试不访问公网。当前测试覆盖：

- 固定时钟与随机源；
- Session 日志脱敏和 Cookie 合并；
- MD5、SHA-1、AES、RSA、KRC、MID；
- standard/lite 全部签名；
- 三个端点的最终 URL、query 顺序、编码、headers 和 body；
- 请求便利方法、歌词后处理、业务错误与 SSA 错误映射；
- 动态端点注册表拒绝任意名称。
- C ABI Client 生命周期、owned bytes 重复释放、异步 callback 和取消；

### 重新生成 parity fixtures

fixture 只使用合成数据，不包含真实账号、token、手机号或设备信息：

```sh
cd " 参考/KuGouMusicApi-1.6.0"
npm install --ignore-scripts --no-package-lock
cd ../..
node tests/parity/generate_protocol_fixtures.js --write
node tests/parity/generate_request_fixtures.js --write
cargo test --workspace --locked
```

生成脚本不发送网络请求。生成后的 JSON 应检查 diff 并提交，以便普通 Rust CI 无需安装 Node.js。

## 安全和项目边界

- 本项目只实现库模式，不提供 Express、CORS 或静态页面服务；
- 不自动绕过验证码、风控、付费或版权控制；
- 不在日志中输出 token、Cookie、手机号、授权头或完整敏感 URL；
- MD5/SHA-1 仅用于上游协议兼容，不能用于新密码存储或完整性设计；
- 代理默认关闭，启用时调用方需要理解代理可以观察流量元数据；
- 在线调用和内容使用必须遵守上游服务条款、版权、所在地法律和应用商店政策。

## 下一步

1. 为 C header 加入自动生成与 ABI diff 检查；
2. 在真实 Windows、Android、iOS 环境完成动态库/静态库加载测试；
3. 显式启用三个只读端点的在线 smoke test；
4. 按 endpoint inventory 迁移高价值只读接口。

当前仓库尚未承诺 168 个接口全部兼容，也尚未发布可用于生产环境的二进制包。
