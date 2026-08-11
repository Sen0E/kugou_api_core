# KuGouMusicApi 1.6.0 Rust 跨平台重写开发指南

> 文档状态：设计基线（2026-08-06）  
> 参考实现：` 参考/KuGouMusicApi-1.6.0`（注意目录名前有一个空格）  
> 目标平台：Linux、Windows、Android、iOS  
> 目标调用方式：Rust 原生 API、Flutter/Dart 函数调用、稳定 C ABI；按需生成 Swift/Kotlin/Python 绑定  
> 本文只规划“库模式”，不把 Express HTTP 服务作为第一阶段目标。

## 1. 结论

推荐把项目实现为“一个纯 Rust 业务核心 + 多个薄绑定层”，而不是把 Node.js 服务逐行翻译成 Rust，也不要让核心 crate 依赖 Flutter：

```text
Flutter/Dart ── flutter_rust_bridge ─┐
Swift/Kotlin/Python ── UniFFI（可选）├── kugou-api（唯一业务实现）
C/C++/其他语言 ── 稳定 C ABI ───────┘
Rust 应用 ────────────────────────────┘
```

核心决策如下：

1. `kugou-api` 暴露异步、可测试的 Rust API，负责会话、签名、加密、请求和业务接口；端点响应统一保留原始 JSON。
2. 首先实现动态兼容入口 `Client::call_raw(endpoint, params)`，让 168 个旧接口可以分批迁移；常用接口提供请求侧便利方法，但不为每种上游响应建立数据模型。
3. Flutter 首选 `flutter_rust_bridge` v2。它直接支持异步 Rust、对象和错误映射，调用体验比手写 `dart:ffi` 好。
4. 同时保留小而稳定的 C ABI。C ABI 是其他语言的最低公共边界，不导出 Rust struct、`String`、`Vec`、trait 或 Tokio 类型。
5. Android/Linux/Windows 产出动态库；iOS 产出静态库并封装为 XCFramework。
6. HTTP 客户端优先使用 `reqwest + rustls`，避免移动端额外处理 OpenSSL；会话状态由 `Client` 实例持有，不使用进程全局环境变量。
7. 不一次性承诺全部接口完全等价。按“协议内核 → 只读公开接口 → 登录会话 → 写接口 → 上传/验证码特殊接口”的顺序迁移。

## 2. 本次参考项目调查结果

### 2.1 规模和入口

本地静态调查结果：

| 项目 | 结果 |
|---|---:|
| `module/*.js` | 168 个 |
| `interface.d.ts` 请求参数接口 | 167 个 |
| `interface.d.ts` 导出函数 | 168 个（包含少量基础设施函数） |
| 模块与 util 源码 | 7,361 行 |
| `interface.d.ts` | 2,760 行 |
| 显式 GET 配置 | 58 处 |
| 显式 POST 配置 | 111 处 |
| Android 签名请求 | 159 处 |
| Web 签名请求 | 4 处 |

`main.js` 动态扫描 `module/`，以文件名作为函数名，并向每个模块注入统一的 `createRequest`。这说明真正应该先迁移的不是 168 个端点，而是它们共同依赖的协议内核。

### 2.2 协议内核

`util/request.js` 集中处理：

- 默认 `dfid`、`mid`、`uuid`、`appid`、`clientver`、`clienttime`；
- token、userid 和设备 Cookie；
- Android、Web、register 三类 signature；
- 特殊 `signKey`；
- User-Agent、路由头、设备头和 IP 透传；
- HTTP 代理；
- JSON、字节响应与 `Set-Cookie`；
- SSA 响应头和二次验证结果。

`util/crypto.js`、`util/helper.js` 和 `util/util.js` 还包含：

- MD5、SHA-1；
- AES-CBC/PKCS#7；
- RSA 原始模幂、RSA PKCS#1 v1.5、RSA-OAEP SHA-256；
- KRC 歌词 XOR + zlib 解码；
- MID 大整数转换；
- Cookie、随机设备信息和签名参数的精确序列化。

这些算法的“字节级兼容”比算法名称相同更重要。例如对象字段顺序、JSON 紧凑格式、参数排序、大小写、空值表示、请求体是否计入签名都会改变结果。

### 2.3 特殊接口不能按普通端点机械迁移

- `audio_match` 接收二进制音频指纹。
- `register_dev`、`playlist_del`、云盘接口处理二进制响应。
- `user_cloud_upload` 包含授权、初始化、分片上传、完成、加密入库等多步骤状态机。
- `login_qr_create` 需要生成二维码图片/base64。
- 微信登录模块绕过公共请求层，直接调用 axios。
- `lyric` 需要 base64 和 KRC 解码。
- 部分接口会组合调用其他模块。
- `public/` 中存在验证码页面、WebGL 指纹脚本和 WASM；它们不是普通 Rust HTTP 库可以透明替代的 UI 能力。

因此特殊接口要单独设计，而不是塞进一个巨大的 `match endpoint` 中。

### 2.4 已发现的跨移动端风险

参考代码中仍有 `http://` 上游，包括登录、KMR、上传和广告类域名。Android 9/API 28 起，平台网络安全配置默认禁用明文流量；Apple ATS 对 URL Loading System 默认要求安全连接。Rust 自带 TLS/原生 socket 是否直接受这些机制拦截取决于最终 transport，但不能把“技术上绕过平台网络栈”当成安全或商店合规方案。应先验证这些域名是否有等价 HTTPS 地址。确实没有时，仅为必要域名记录风险；若宿主或某条流程使用平台网络栈，再配置逐域名例外，不能全局允许明文流量。

参考：

- [Android Network Security Configuration](https://developer.android.com/privacy-and-security/security-config)
- [Apple NSAppTransportSecurity](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity)

## 3. 范围定义与兼容目标

### 3.1 第一版包含

- 标准版和 lite 两种 `Platform` 配置；
- 多实例 `Client`；
- 显式 `Session` 导入、导出和更新；
- 请求超时、代理、取消、日志脱敏；
- 统一响应和错误模型；
- 签名、加密、KRC 解码；
- Flutter/Dart 的异步函数调用；
- Linux、Windows、Android、iOS 构建产物；
- 高优先级只读接口与登录接口；
- 旧接口名兼容的 `call_raw`。

### 3.2 第一版不包含

- Express 服务器、CORS、静态网页服务和服务器缓存；
- Flutter Web/WASM；本目标中的 Android/iOS/桌面 Flutter 都使用原生库；
- 自动模拟或绕过验证码、风控、行为检测；验证码应交给宿主 UI 和用户完成；
- 在库中持久化账号密码、token 或设备秘密；
- 未经验证的全部 168 接口“完全支持”声明。

如果以后仍需要 HTTP 服务，应另建 `kugou-server` 二进制 crate，通过调用同一个 `kugou-api` 实现，不要把服务端概念放回核心库。

## 4. 推荐仓库结构

当前根 crate 只是最小模板。建议改成 Cargo workspace：

```text
kugou_api_core/
├── Cargo.toml                       # workspace
├── Cargo.lock
├── crates/
│   ├── kugou-api/                   # 业务核心；不含任何语言绑定
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── client.rs
│   │   │   ├── config.rs
│   │   │   ├── error.rs
│   │   │   ├── response.rs
│   │   │   ├── session.rs
│   │   │   ├── transport.rs
│   │   │   ├── protocol/
│   │   │   │   ├── crypto.rs
│   │   │   │   ├── signature.rs
│   │   │   │   ├── device.rs
│   │   │   │   ├── cookie.rs
│   │   │   │   └── krc.rs
│   │   │   └── endpoints/
│   │   │       ├── mod.rs
│   │   │       ├── auth.rs
│   │   │       ├── search.rs
│   │   │       ├── song.rs
│   │   │       ├── playlist.rs
│   │   │       ├── user.rs
│   │   │       └── cloud.rs
│   │   └── tests/
│   ├── kugou-ffi/                   # 稳定 C ABI
│   │   ├── src/lib.rs
│   │   └── cbindgen.toml
│   └── xtask/                       # 构建、打包、接口清单生成
├── bindings/
│   └── flutter/kugou_api/           # 可发布的 Flutter plugin/package
├── include/kugou_api.h              # 由 cbindgen 生成并纳入 ABI 检查
├── tests/
│   ├── fixtures/                    # 脱敏 golden vectors
│   ├── parity/                      # JS/Rust 差分测试
│   └── live/                        # 显式启用的在线 smoke test
├── docs/
│   ├── endpoint-inventory.md
│   ├── compatibility.md
│   └── adr/                         # 关键架构决策
└──  参考/KuGouMusicApi-1.6.0/       # 只读参考，不参与发行包
```

不要让 `kugou-api` 依赖 `kugou-ffi` 或 Flutter。依赖方向只能由绑定层指向核心层。

## 5. 核心 Rust API 设计

### 5.1 配置、会话、客户端

建议的公开模型：

```rust
#[derive(Clone, Debug)]
pub enum Platform {
    Standard,
    Lite,
}

#[derive(Clone, Debug)]
pub struct ClientConfig {
    pub platform: Platform,
    pub timeout: std::time::Duration,
    pub proxy: Option<String>,
    pub user_agent: Option<String>,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Session {
    pub token: Option<String>,
    pub user_id: Option<u64>,
    pub dfid: Option<String>,
    pub mid: String,
    pub guid: String,
    pub dev: String,
    pub mac: String,
    pub webgl: Option<String>,
    pub extra_cookies: std::collections::BTreeMap<String, String>,
}

#[derive(Clone)]
pub struct Client {
    // 内部使用 Arc；字段不直接公开
}

impl Client {
    pub fn new(config: ClientConfig, session: Option<Session>) -> Result<Self, Error>;
    pub fn session_snapshot(&self) -> Session;
    pub async fn call_raw(
        &self,
        endpoint: EndpointId,
        params: serde_json::Value,
    ) -> Result<ApiResponse<serde_json::Value>, Error>;

    pub async fn search(&self, req: SearchRequest)
        -> Result<ApiResponse<SearchResponse>, Error>;
}
```

设计要求：

- `Platform` 是每个客户端的配置，不能再读 `process.env.platform` 之类的全局状态。
- `Session` 可序列化，但 `Debug` 和日志必须自动隐藏 token、手机号、授权头。
- 多个账号必须能同时创建多个 `Client`，互不污染。
- 所有请求都接受取消；Flutter 页面销毁后不能留下无限运行的请求。
- 时钟和随机源在内部通过 trait 注入，测试中使用固定值。
- 默认超时必须有限；分别设置 connect/read/overall timeout 更好。

### 5.2 双层 API：动态兼容 + 请求便利方法

一次性完整建模所有不稳定上游响应会严重拖慢迁移。因此响应统一使用
`ApiResponse<serde_json::Value>`；常用端点只在请求侧增加便利方法：

```rust
pub enum EndpointId {
    Search,
    SongUrl,
    Lyric,
    LoginCellphone,
    // 由显式清单维护；不接受任意 URL
}

// 覆盖速度优先
client.call_raw(EndpointId::Search, json!({
    "keywords": "海阔天空",
    "page": 1
})).await?;

// 请求参数调用体验优先；响应仍是完整 JSON
client.search(SearchRequest {
    keywords: "海阔天空".into(),
    page: 1,
    page_size: 30,
}).await?;
```

`call_raw` 只能选择编译期登记的 `EndpointId`，不能接受任意 base URL。这样既保留旧接口覆盖能力，也避免绑定层变成不受控的签名代理或 SSRF 工具。

### 5.3 响应与错误

不要复制 Node 版“业务失败也伪装成 HTTP 502”的语义到核心内部。建议区分：

```rust
pub struct ApiResponse<T> {
    pub upstream_status: u16,
    pub body: T,
    pub set_cookies: Vec<String>,
    pub ssa_code: Option<String>,
    pub request_id: Option<String>,
}

pub enum Error {
    InvalidArgument { field: String, message: String },
    Transport { message: String, retryable: bool },
    Timeout,
    Cancelled,
    Decode { message: String },
    Crypto { operation: String },
    Upstream { code: Option<i64>, message: String, body: Option<serde_json::Value> },
    VerificationRequired { ssa_code: String, challenge: Option<serde_json::Value> },
    UnsupportedEndpoint { endpoint: String },
    Internal { message: String },
}
```

绑定层把错误映射成各语言的异常/Result。为了兼容旧调用者，可以额外提供 `LegacyApiResponse` 转换，但不让它污染核心错误模型。

### 5.4 传输层接口

业务模块不应直接依赖 `reqwest::Client`，而应依赖内部 transport trait：

```rust
#[async_trait::async_trait]
pub trait Transport: Send + Sync {
    async fn execute(&self, request: Request) -> Result<Response, TransportError>;
}
```

收益是：

- 单元测试不联网；
- 可精确断言最终 URL、参数顺序、头和 body；
- 可以为特殊上传实现流式 body；
- 将来可替换系统网络栈而不改 168 个接口。

生产实现用一个长生命周期连接池，不要每次函数调用创建 HTTP client。

## 6. 协议内核实现顺序

### 6.1 确定性基础设施

先实现并测试：

1. `Clock`：秒和毫秒时间戳；
2. `RandomSource`：安全随机字节、协议所需字符集；
3. Cookie 解析/合并；
4. 设备信息生成、导入和导出；
5. 参数值的 JavaScript 兼容字符串化；
6. JSON 紧凑序列化规则。

不要直接用 `HashMap` 迭代顺序参与签名。需要字典序时显式收集并排序；需要请求体原始字节时，在签名前只序列化一次并复用同一份 bytes。

### 6.2 密码与编码模块

按本地参考实现建立 golden vector：

- MD5、SHA-1；
- Android/Web/Register signature；
- `signKey`、`signParams`、`signCloudKey`、`signParamsKey`；
- AES-128/256-CBC + PKCS#7 的 key/IV/hex/base64 规则；
- RSA PKCS#1 v1.5、OAEP-SHA256、原始 RSA 的左侧/右侧补零语义；
- KRC 文件头、循环 XOR、zlib inflate 和 UTF-8；
- MID 的 MD5 hex → 十进制大整数。

注意：RustCrypto crate 通常提供的是安全原语，不会自动复刻 CryptoJS/node-forge 的输入归一化和输出格式。兼容层必须明确每一步的 bytes。

### 6.3 请求构造器

实现一个纯函数式构造阶段：

```text
Endpoint spec + request + session + clock
                    │
                    ▼
默认参数合并 → body 序列化 → 签名 → URL/query/header
                    │
                    ▼
               PreparedRequest
```

`PreparedRequest` 可完整测试且不含网络行为。每个 endpoint 只负责声明：

- method、base URL、path；
- query/body 字段及默认值；
- signature 类型和是否计入 body；
- 特殊 header；
- response 类型；
- response 后处理器。

不要把 168 个接口做成数据文件 DSL。多数端点很简单，但登录、上传和二进制接口需要普通 Rust 代码；过早设计 DSL 会增加维护成本。

## 7. 接口迁移分批计划

### Phase 0：清单和兼容基线

- 从 `interface.d.ts` 提取 168 个导出名、参数和分类；
- 人工对照每个 JS 文件，标记 method、host、签名、body、二进制、依赖接口；
- 建立 `endpoint-inventory.md`，状态只能是 `unreviewed / specified / implemented / parity-tested / live-tested`；
- 固定 Node 参考版本和测试时钟/随机数；
- 先发现参考实现自己的类型漂移和失效接口，不把缺陷盲目复制。

### Phase 1：协议内核 + 3 个纵向切片

选三个能覆盖主要能力的接口：

1. `server_now`：最简单网络链路；
2. `search`：GET、默认参数、Android signature、路由头；
3. `lyric`：base64、二进制/KRC 后处理。

完成 Rust 原生调用、C ABI、Flutter 示例和四平台构建后，再扩展接口数量。这样能尽早证明整个交付链，而不只是证明 Rust 能发 HTTP。

### Phase 2：高价值只读接口

- 搜索、热搜、建议；
- 歌曲详情、URL、歌词、图片；
- 专辑、歌手、歌单、排行榜；
- FM、推荐、评论。

此阶段适合批量迁移，因为接口大多是一次请求和少量响应转换。

### Phase 3：设备与登录会话

- `register_dev`；
- 手机验证码、账号登录、token 刷新；
- 二维码登录；
- 用户信息、VIP、历史和歌单。

验收重点是 Session 更新、Cookie 合并、多个 Client 隔离以及敏感日志脱敏。

### Phase 4：写操作与复合流程

- 收藏/创建/删除歌单；
- 添加/删除歌曲；
- 关注/取消关注；
- 播放历史提交；
- 云盘匹配、删除和上传。

写操作的在线测试默认关闭，必须使用专门测试账号和可回滚数据。

### Phase 5：验证码、音频与边缘接口

- SSA challenge 只输出 challenge 数据，由宿主 UI 展示并让用户完成；
- 二维码生成既可由 Rust 生成 PNG bytes，也可把 URL 返回给 Flutter 侧生成；建议后者以减小核心依赖；
- `audio_match` 使用 `Vec<u8>`/Dart `Uint8List`，不要 base64 后再跨 FFI；
- 上传使用 stream/chunk 接口，避免 Dart、FFI、Rust 三份完整文件驻留内存。

## 8. Flutter 集成方案

> 实现更新（2026-08-11）：Flutter 3.38 起官方推荐 `package_ffi` 与 Native
> Assets build hook。当前仓库因此直接复用稳定 C ABI，并通过
> `native_toolchain_rust` 自动构建 Rust 产物，而没有引入另一套 FRB runtime/glue。
> 选择依据和回调生命周期约束见 `docs/adr/0002-flutter-native-assets.md`。

### 8.1 为什么选 flutter_rust_bridge v2

`dart:ffi` 官方支持 Dart Native 调用 C ABI，但手工管理异步回调、内存、对象句柄和错误比较繁琐。`flutter_rust_bridge` v2 可以从普通 Rust API 生成 Dart glue，支持 async、对象和复杂类型，适合本项目的网络客户端。

官方/项目资料：

- [Flutter：Bind to native code using FFI](https://docs.flutter.dev/platform-integration/bind-native-code)
- [Dart C interop](https://dart.dev/interop/c-interop)
- [flutter_rust_bridge v2 文档](https://cjycode.com/flutter_rust_bridge/)
- [flutter_rust_bridge Quickstart](https://cjycode.com/flutter_rust_bridge/quickstart)

版本必须锁定：Rust runtime crate、Dart package 和 codegen CLI 使用相同兼容版本，并在 CI 中校验生成文件无 diff。Native Assets/build hooks 正在快速演进，不要在脚本里假设某个 beta CLI 永远有效；采用时以锁定版本的官方 quickstart 为准。

### 8.2 Flutter 暴露 API

Flutter 层不应暴露 168 个顶级全局函数，建议是状态对象：

```rust
pub struct FlutterClient {
    inner: kugou_api::Client,
}

impl FlutterClient {
    pub fn create(config: FlutterClientConfig) -> Result<Self, FlutterError>;
    pub async fn call_raw(
        &self,
        endpoint: String,
        params_json: String,
    ) -> Result<String, FlutterError>;
    pub async fn search(&self, request: SearchRequest)
        -> Result<SearchResponse, FlutterError>;
    pub fn export_session_json(&self) -> Result<String, FlutterError>;
}
```

Dart 调用目标：

```dart
await RustLib.init();

final client = FlutterClient.create(
  config: const FlutterClientConfig(platform: KugouPlatform.standard),
);

final result = await client.search(
  request: const SearchRequest(keywords: '海阔天空', page: 1),
);
```

Flutter 包为常用端点封装请求方法，并提供通用 JSON path 访问器；响应不建立 endpoint-specific model。不要让应用业务代码到处拼 endpoint 字符串。

### 8.3 Flutter 包形态

产出一个可复用 Flutter plugin/package，而不是只在某个示例 App 内嵌 Rust：

```text
bindings/flutter/kugou_api/
├── pubspec.yaml
├── lib/
│   ├── kugou_api.dart               # 稳定 Dart facade
│   └── src/generated/               # FRB 生成代码
├── rust/                             # 指向 workspace 或使用 path dependency
├── example/
└── test/
```

Flutter facade 负责：

- 将生成 API 整理成稳定、符合 Dart 习惯的命名；
- 会话交给宿主的 Keychain/Keystore/Secure Storage 持久化；
- App 生命周期变化时取消无用请求；
- 验证码、二维码和授权跳转由 UI 层完成。

## 9. 通用 C ABI

Rust Reference 说明 `staticlib` 适合把 Rust 链接进非 Rust 应用，`cdylib` 用于生成系统动态库。参见 [Rust Reference: Linkage](https://doc.rust-lang.org/stable/reference/linkage.html)。

建议 C API 保持极小：

```c
typedef struct kg_client kg_client_t;
typedef uint64_t kg_request_id_t;

typedef struct {
  const uint8_t *ptr;
  size_t len;
} kg_bytes_view_t;

typedef struct {
  uint8_t *ptr;
  size_t len;
  size_t capacity;
} kg_owned_bytes_t;

typedef void (*kg_completion_t)(
    kg_request_id_t request_id,
    int32_t status,
    kg_bytes_view_t payload,
    void *user_data);

int32_t kg_client_new(
    kg_bytes_view_t config_json,
    kg_client_t **out_client,
    kg_owned_bytes_t *out_error);

kg_request_id_t kg_client_call(
    kg_client_t *client,
    kg_bytes_view_t endpoint,
    kg_bytes_view_t params_json,
    kg_completion_t completion,
    void *user_data);

void kg_request_cancel(kg_client_t *client, kg_request_id_t request_id);
void kg_client_free(kg_client_t *client);
void kg_owned_bytes_free(kg_owned_bytes_t bytes);
uint32_t kg_abi_version(void);
```

ABI 规则：

- 所有导出函数使用 `extern "C"` 和固定宽度整数；
- 不跨边界传 Rust enum、bool、slice layout、`String`、`Vec` 或 borrowed object；
- 谁分配谁释放，每种 owned 返回值只有一个明确的 free 函数；
- `client` 和 `request_id` 是不透明句柄，重复释放和无效句柄返回错误，不能造成 UB；
- 回调 payload 的生命周期写进头文件；回调返回后立即失效，长期保存必须复制；
- 完成回调可能发生在 Rust worker thread；宿主不得直接更新 UI，必须切回自己的主线程/调度器；
- 回调时不持有 Rust mutex，避免宿主重入死锁；
- 每个同步入口和异步任务都处理 panic 并转换为内部错误，panic/异常不能跨 FFI 边界。Rust Nomicon 明确警告跨 FFI unwinding 的风险：[FFI and unwinding](https://doc.rust-lang.org/nomicon/ffi.html#ffi-and-unwinding)；
- 导出符号使用 `kg_` 前缀，发布时用 symbol list 检查意外导出；
- `kg_abi_version()` 与语义版本分开管理。

头文件建议用 cbindgen 生成，但生成结果要经过审阅并进入 ABI diff 测试。

## 10. Swift/Kotlin/Python 绑定选项

如果只要求 Flutter，先不要引入 UniFFI。若还要求原生 Swift、Kotlin 或 Python 的自然对象 API，可新增独立 `kugou-uniffi` crate，仍然只调用 `kugou-api`。

UniFFI 官方支持 Kotlin、Swift、Python，并强调它负责生成绑定、不负责跨平台打包。参见 [UniFFI User Guide](https://mozilla.github.io/uniffi-rs/) 和 [Generating bindings](https://mozilla.github.io/uniffi-rs/latest/bindings.html)。

不要让 FRB、UniFFI、手写 C ABI 的注解同时侵入核心公开模型。必要时在各绑定 crate 中定义 DTO 并做转换。

## 11. 各平台构建与交付

Rust 官方平台支持以 target triple 表示，完整列表见 [rustc Platform Support](https://doc.rust-lang.org/rustc/platform-support.html)。

### 11.1 Linux

首批目标：

- `x86_64-unknown-linux-gnu`
- `aarch64-unknown-linux-gnu`（如需要 ARM Linux）

产物：`libkugou_ffi.so`，同时发布 header、checksum、许可证和版本信息。若选择 musl，要先验证 TLS、DNS 和 Flutter desktop 插件加载，不要把“可编译”等同于“可运行”。

### 11.2 Windows

首批目标：

- `x86_64-pc-windows-msvc`
- 可选 `aarch64-pc-windows-msvc`

产物：`kugou_ffi.dll`、import library 和 header。优先 MSVC 工具链；CI 在真实 Windows runner 上执行加载和网络 smoke test，不能只在 Linux 交叉编译后宣称支持。

### 11.3 Android

推荐 ABI/target 映射：

| Android ABI | Rust target | 优先级 |
|---|---|---|
| `arm64-v8a` | `aarch64-linux-android` | 必须 |
| `armeabi-v7a` | `armv7-linux-androideabi` | 按产品最低设备决定 |
| `x86_64` | `x86_64-linux-android` | 模拟器/测试 |

Rust 官方 Android target 需要 Android NDK，见 [rustc Android targets](https://doc.rust-lang.org/rustc/platform-support/android.html)；Android 官方 ABI 定义见 [Android NDK ABIs](https://developer.android.com/ndk/guides/abis.html)。

产物 `.so` 放入插件对应 ABI 的 `jniLibs` 或交给 FRB 的构建后端打包。应用必须声明网络权限：

```xml
<uses-permission android:name="android.permission.INTERNET" />
```

最低 API level 由 Flutter 产品和依赖共同决定，不要只依据 Rust 能构建的最低值。若不得不兼容 HTTP，应记录风险和移除计划；使用 Android 平台网络栈的流程只在 `network_security_config.xml` 对特定域名开放。还要单独验证所选 Rust transport 的实际行为，因为原生 socket 不应假定会自动继承 Java/Kotlin 网络栈的安全配置。

### 11.4 iOS

目标：

- `aarch64-apple-ios`：真机；
- `aarch64-apple-ios-sim`：Apple Silicon 模拟器；
- `x86_64-apple-ios`：Intel 模拟器（若仍需支持）。

Rust 官方说明 iOS 交叉编译需要 macOS 上的相应 Xcode SDK，见 [rustc Apple iOS targets](https://doc.rust-lang.org/stable/rustc/platform-support/apple-ios.html)。因此 iOS 发布构建必须运行在 macOS，不能在 Linux runner 完成完整交付。

推荐用 `staticlib` 分别构建真机和模拟器，再用 `xcodebuild -create-xcframework` 打包，不能用 lipo 把 iOS 真机与模拟器塞进同一个 slice。Apple 的要求与示例见 [Creating a multiplatform binary framework bundle](https://developer.apple.com/documentation/xcode/creating-a-multi-platform-binary-framework-bundle)。

若发现 HTTP 上游，先验证 HTTPS；使用 Apple URL Loading System 的流程把例外限制到具体 `NSExceptionDomains`，不要设置全局 `NSAllowsArbitraryLoads=YES`。若 Rust transport 不走 URL Loading System，也仍要执行同等级别的安全与上架审查。

## 12. 依赖选型原则

建议能力与候选 crate：

| 能力 | 候选 | 约束 |
|---|---|---|
| async runtime | Tokio | 核心对外只暴露 async，不泄漏 runtime handle |
| HTTP | reqwest | 关闭默认 TLS feature，显式选择 rustls；复用 Client |
| JSON | serde / serde_json | 签名 body 只序列化一次 |
| error | thiserror | FFI 层再转稳定错误码 |
| secret | secrecy / zeroize | token 不进入 Debug；按实际威胁模型使用 |
| hash | md-5 / sha1 | 仅为协议兼容，不用于密码存储 |
| AES/RSA | RustCrypto 生态 | 用 golden vector 验证 padding 和编码 |
| zlib | flate2 | 验证 Android/iOS 后端，避免意外系统依赖 |
| QR | qrcode（可选） | 更推荐 Flutter UI 层生成 |
| C header | cbindgen | 输出进入 ABI 审查 |
| Flutter | flutter_rust_bridge v2 | runtime/codegen/Dart 版本一起锁定 |

具体版本不要复制本文中的假设数字。实现每个里程碑时通过 `cargo add`/`pub` 选择当时稳定版本，提交 lockfile，并检查：

- 是否支持全部 target；
- 是否引入 OpenSSL、CMake、Perl 或系统动态库；
- 许可证和安全公告；
- MSRV 与 Flutter 构建环境；
- release 二进制体积。

## 13. 测试策略

### 13.1 Golden tests

从 JS 参考实现生成脱敏固定向量，每条包含：

- 固定 platform、clock、random bytes、session；
- 输入 params 和原始 body bytes；
- 最终 query、header、签名；
- 加解密中间值与输出；
- 二进制响应用 base64 fixture 保存。

禁止将真实 token、手机号、Cookie、上传授权和用户内容提交到仓库。

### 13.2 差分测试

同一 fixture 同时调用 JS 和 Rust 的“构造请求但不发送”入口，然后比较：

- URL 与 query 的每一个字符；
- header 值；
- body bytes；
- signature；
- response 后处理结果。

每迁移一个端点，必须至少有一条差分 fixture。只有 `implemented` 没有 `parity-tested` 的接口不能计入兼容率。

### 13.3 在线测试

- 默认 `cargo test` 不访问公网；
- 在线测试通过显式 feature/env 开启；
- 只读接口每日 smoke；
- 登录和写接口使用专用账号、限速和人工授权；
- 上游变化失败要与 Rust 回归失败区分；
- 不在 CI 日志输出完整 URL query，因为 query 可能含 token。

### 13.4 FFI 与平台测试

- C harness 测试 new/call/cancel/free、空指针、无效 UTF-8、重复释放；
- Dart integration test 在 Android emulator、iOS simulator、Linux、Windows 各跑一次；
- 测试 App 退出、页面销毁、网络切换、超时、代理失败和取消；
- 检查导出 symbol、动态依赖、架构 slice 和 release 包能否被干净示例工程加载；
- 对公开 C header 做 ABI diff；破坏性变更必须提升 ABI major。

## 14. CI/CD

建议流水线：

1. `fmt`、`clippy`、文档、依赖许可证/安全检查；
2. Linux/Windows/macOS 核心单元测试；
3. golden/parity 测试；
4. Android 三 target build；
5. iOS device/simulator staticlib + XCFramework build（macOS runner）；
6. Flutter analyze/test；
7. 四平台 Flutter example integration test；
8. 产物 symbol/arch/dependency 检查；
9. 生成 SBOM、SHA-256 checksum 和 release manifest；
10. tag 才发布，日常 CI 不上传生产二进制。

release manifest 至少记录：源码 commit、rustc、Cargo.lock hash、Flutter/Dart/FRB 版本、NDK/Xcode 版本、target、最低系统版本、产物 checksum。

## 15. 安全、隐私、合规

参考项目声明仅供学习并包含逆向得到的签名盐、公钥和模拟行为逻辑。重写前应单独确认：

- 原项目 MIT 许可只覆盖项目代码，不代表拥有上游 API、音乐、歌词、封面或用户数据的权利；
- 检查酷狗服务条款、版权、所在地法律和应用商店政策；
- 不实现自动绕过验证码、风控、付费或版权控制；
- 不把密钥、token、Cookie、手机号、设备标识写入日志、崩溃报告或 analytics；
- token 的持久化由宿主使用 Android Keystore/iOS Keychain 等安全存储；
- 代理默认关闭，启用代理时明确提示其能看到流量元数据；
- 对写操作、上传和账号操作增加显式用户动作，不在后台静默执行；
- 明文 HTTP 接口在启用前做风险接受，不传登录秘密时也不能假设安全。

密码算法中的 MD5/SHA-1 是上游协议兼容要求，只能封装在 `protocol` 模块，不得复用于本项目的密码存储、完整性保护或新协议设计。

## 16. 里程碑与完成定义

### M0：可重复的协议基线（约 1–2 周）

- endpoint inventory 完成；
- 固定时钟/随机源的 JS fixture 生成器；
- crypto/signature/KRC/MID golden tests；
- 核心目录和 CI 骨架。

### M1：跨平台纵向 MVP（约 2–4 周）

- `Client`、`Session`、transport、`call_raw`；
- `server_now`、`search`、`lyric`；
- Flutter example 可在 Linux/Windows/Android/iOS 调用；
- C ABI harness 通过；
- 四平台产物可加载。

### M2：只读常用 API（约 3–6 周）

- 搜索、歌曲、歌词、歌手、专辑、歌单、排行等；
- 请求便利方法覆盖主要 UI 用例，响应统一保留原始 JSON；
- compatibility 表公开真实支持状态。

### M3：登录和用户态（约 3–6 周）

- 设备注册、登录、会话刷新；
- 多账号隔离；
- 用户驱动验证码流程；
- 敏感信息审查和移动端真机测试。

### M4：写操作和特殊流程（按需）

- 歌单写操作、关注、历史；
- 云盘流式上传；
- 音频指纹；
- 其余接口按 inventory 完成。

某个接口的“完成”必须同时满足：实现、JS 差分通过、错误映射完成、至少一个目标平台集成测试通过、文档列出参数和限制。仅仅能编译不算完成。

## 17. 第一批实际开发任务

按以下顺序开工最稳妥：

1. 把当前根 `Cargo.toml` 改为 workspace，并创建 `kugou-api`、`kugou-ffi`、`xtask`；
2. 编写 endpoint inventory 生成器，读取 `module/*.js` 和 `interface.d.ts`，生成初始 CSV/Markdown 后人工校正；
3. 给 JS 参考实现增加纯测试入口：输入固定 clock/random/session，输出 PreparedRequest，不发网络；
4. 在 Rust 实现 `Clock`、`RandomSource`、`Session`、Cookie、MID；
5. 实现签名和 crypto golden tests，全部通过后再写 HTTP；
6. 实现 transport 与 `server_now/search/lyric`；
7. 创建 Flutter plugin，完成 Linux 本机调用；
8. 完成 Windows DLL、Android `.so`、iOS XCFramework；
9. 在四平台 example 上做一次端到端调用；
10. 再开始批量迁移只读接口。

## 18. 验收清单

- [ ] 核心 crate 不依赖 Flutter、Dart、JNI、Swift 或 UI。
- [ ] 同一进程可以同时使用 standard/lite 和多个账号。
- [ ] 固定输入下 Rust 与 JS 的签名、body bytes 完全一致。
- [ ] 日志和错误不泄露 token、Cookie、手机号、授权头。
- [ ] 动态兼容入口只允许登记的 EndpointId，不接受任意 URL。
- [ ] Flutter 调用是异步且可取消，不阻塞 UI isolate。
- [ ] 二进制数据不经过不必要的 JSON/base64 多次复制。
- [ ] FFI 内存所有权、线程、回调生命周期写入头文件。
- [ ] panic 不跨 FFI 边界。
- [ ] Android 真机、iOS 真机/模拟器、Linux、Windows 均实际加载测试。
- [ ] HTTP 上游已升级为 HTTPS，或只有经审查的逐域名例外。
- [ ] iOS 产物包含 device/simulator 正确 slice。
- [ ] 每个宣称支持的接口至少达到 `parity-tested`。
- [ ] 发布包包含版本、target、工具链、checksum、许可和兼容清单。

## 19. 资料索引

- [Rust 平台支持与 target 列表](https://doc.rust-lang.org/rustc/platform-support.html)
- [Rust Android target](https://doc.rust-lang.org/rustc/platform-support/android.html)
- [Rust iOS target](https://doc.rust-lang.org/stable/rustc/platform-support/apple-ios.html)
- [Rust crate linkage：staticlib/cdylib](https://doc.rust-lang.org/stable/reference/linkage.html)
- [Rust Nomicon：FFI](https://doc.rust-lang.org/nomicon/ffi.html)
- [Flutter 原生代码绑定](https://docs.flutter.dev/platform-integration/bind-native-code)
- [Dart C interop](https://dart.dev/interop/c-interop)
- [flutter_rust_bridge](https://cjycode.com/flutter_rust_bridge/)
- [flutter_rust_bridge Quickstart](https://cjycode.com/flutter_rust_bridge/quickstart)
- [Android NDK ABI](https://developer.android.com/ndk/guides/abis.html)
- [Android Network Security Configuration](https://developer.android.com/privacy-and-security/security-config)
- [Apple XCFramework](https://developer.apple.com/documentation/xcode/creating-a-multi-platform-binary-framework-bundle)
- [Apple ATS](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity)
- [UniFFI](https://mozilla.github.io/uniffi-rs/)

---

这份设计的核心不是“用 Rust 模仿 Node.js 文件布局”，而是先把不稳定的上游协议封装成可验证的 Rust 核心，再让各语言绑定保持薄、稳定、可替换。这样才能同时获得跨平台、函数调用、可测试性和长期维护能力。
