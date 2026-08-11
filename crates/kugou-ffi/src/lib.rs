//! Stable, JSON-based C ABI for `kugou-api`.

use std::{
    collections::HashMap,
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use futures_util::FutureExt as _;
use kugou_api::{Client, ClientConfig, EndpointId, Error, Platform, Session};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::oneshot;

pub const KG_STATUS_OK: i32 = 0;
pub const KG_ERROR_INVALID_ARGUMENT: i32 = -1;
pub const KG_ERROR_TRANSPORT: i32 = -2;
pub const KG_ERROR_TIMEOUT: i32 = -3;
pub const KG_ERROR_CANCELLED: i32 = -4;
pub const KG_ERROR_DECODE: i32 = -5;
pub const KG_ERROR_CRYPTO: i32 = -6;
pub const KG_ERROR_UPSTREAM: i32 = -7;
pub const KG_ERROR_VERIFICATION_REQUIRED: i32 = -8;
pub const KG_ERROR_UNSUPPORTED_ENDPOINT: i32 = -9;
pub const KG_ERROR_INTERNAL: i32 = -127;

#[allow(non_camel_case_types)]
#[repr(C)]
pub struct kg_client_t {
    _private: [u8; 0],
}

#[allow(non_camel_case_types)]
pub type kg_request_id_t = u64;

#[allow(non_camel_case_types)]
#[derive(Clone, Copy)]
#[repr(C)]
pub struct kg_bytes_view_t {
    pub ptr: *const u8,
    pub len: usize,
}

#[allow(non_camel_case_types)]
#[derive(Clone, Copy)]
#[repr(C)]
pub struct kg_owned_bytes_t {
    pub ptr: *mut u8,
    pub len: usize,
    /// Opaque allocation token. Callers must preserve it unchanged.
    pub capacity: usize,
}

impl Default for kg_owned_bytes_t {
    fn default() -> Self {
        Self {
            ptr: ptr::null_mut(),
            len: 0,
            capacity: 0,
        }
    }
}

#[allow(non_camel_case_types)]
pub type kg_completion_t = Option<
    unsafe extern "C" fn(
        request_id: kg_request_id_t,
        status: i32,
        payload: kg_bytes_view_t,
        user_data: *mut c_void,
    ),
>;

#[allow(non_camel_case_types)]
pub type kg_owned_completion_t = Option<
    unsafe extern "C" fn(
        request_id: kg_request_id_t,
        status: i32,
        payload: kg_owned_bytes_t,
        user_data: *mut c_void,
    ),
>;

struct ClientHandle {
    client: Client,
    next_request_id: AtomicU64,
    state: Mutex<ClientState>,
}

#[derive(Default)]
struct ClientState {
    closed: bool,
    cancellations: HashMap<kg_request_id_t, oneshot::Sender<()>>,
}

impl ClientHandle {
    fn register_request(&self) -> Option<(kg_request_id_t, oneshot::Receiver<()>)> {
        let (sender, receiver) = oneshot::channel();
        let mut state = lock(&self.state);
        if state.closed {
            return None;
        }
        let request_id = next_nonzero_u64(&self.next_request_id);
        state.cancellations.insert(request_id, sender);
        Some((request_id, receiver))
    }

    fn finish_request(&self, request_id: kg_request_id_t) {
        lock(&self.state).cancellations.remove(&request_id);
    }

    fn cancel(&self, request_id: kg_request_id_t) {
        let sender = lock(&self.state).cancellations.remove(&request_id);
        if let Some(sender) = sender {
            let _ = sender.send(());
        }
    }

    fn close(&self) {
        let senders = {
            let mut state = lock(&self.state);
            state.closed = true;
            state
                .cancellations
                .drain()
                .map(|(_, sender)| sender)
                .collect::<Vec<_>>()
        };
        for sender in senders {
            let _ = sender.send(());
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct FfiConfig {
    platform: FfiPlatform,
    timeout_ms: Option<u64>,
    proxy: Option<String>,
    user_agent: Option<String>,
    session: Option<Session>,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum FfiPlatform {
    #[default]
    Standard,
    Lite,
}

impl From<FfiPlatform> for Platform {
    fn from(value: FfiPlatform) -> Self {
        match value {
            FfiPlatform::Standard => Self::Standard,
            FfiPlatform::Lite => Self::Lite,
        }
    }
}

static CLIENTS: OnceLock<Mutex<HashMap<usize, Arc<ClientHandle>>>> = OnceLock::new();
static NEXT_CLIENT_ID: AtomicUsize = AtomicUsize::new(1);
static OWNED_BYTES: OnceLock<Mutex<HashMap<usize, OwnedAllocation>>> = OnceLock::new();
static NEXT_ALLOCATION_ID: AtomicUsize = AtomicUsize::new(1);
static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

struct OwnedAllocation {
    pointer: usize,
    bytes: Box<[u8]>,
}

/// ABI version is independent from the package semantic version.
#[unsafe(no_mangle)]
pub extern "C" fn kg_abi_version() -> u32 {
    2
}

/// Create a client from UTF-8 JSON configuration.
///
/// # Safety
///
/// `config_json` must describe readable memory for the duration of this call.
/// `out_client` and `out_error` must be null or valid writable pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kg_client_new(
    config_json: kg_bytes_view_t,
    out_client: *mut *mut kg_client_t,
    out_error: *mut kg_owned_bytes_t,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: The caller contract requires valid output pointers.
        unsafe { initialize_outputs(out_client, out_error) };
        match client_new(config_json, out_client) {
            Ok(()) => KG_STATUS_OK,
            Err(error) => {
                // SAFETY: Initialized above and required writable by contract.
                unsafe { write_error(out_error, &error) };
                error_status(&error)
            }
        }
    }))
    .unwrap_or(KG_ERROR_INTERNAL)
}

/// Start an asynchronous endpoint call.
///
/// Returns zero when the client/view/callback is invalid or the runtime cannot
/// be started. All scheduled requests return a nonzero ID and invoke the
/// callback exactly once, including validation and cancellation failures.
///
/// # Safety
///
/// Input views must remain readable for the duration of this function. The
/// callback and `user_data` must remain valid until completion. The callback
/// must not unwind across the C ABI boundary.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kg_client_call(
    client: *mut kg_client_t,
    endpoint: kg_bytes_view_t,
    params_json: kg_bytes_view_t,
    completion: kg_completion_t,
    user_data: *mut c_void,
) -> kg_request_id_t {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(completion) = completion else {
            return 0;
        };
        let Some(handle) = find_client(client) else {
            return 0;
        };
        // SAFETY: The caller guarantees both views for this call.
        let inputs = unsafe { parse_call_inputs(endpoint, params_json) };
        let Some((request_id, cancellation)) = handle.register_request() else {
            return 0;
        };
        let Ok(runtime) = runtime() else {
            handle.finish_request(request_id);
            return 0;
        };
        let user_data = user_data as usize;
        runtime.spawn(run_request(
            handle,
            request_id,
            inputs,
            cancellation,
            completion,
            user_data,
        ));
        request_id
    }))
    .unwrap_or(0)
}

/// Start an asynchronous endpoint call with an owned completion payload.
///
/// Unlike [`kg_client_call`], the callback may retain the payload after it
/// returns. It must eventually release it with [`kg_owned_bytes_free`]. This
/// form is intended for runtimes such as Dart whose cross-thread callback is
/// delivered asynchronously.
///
/// # Safety
///
/// Input views must remain readable for the duration of this function. The
/// callback and `user_data` must remain valid until completion. The callback
/// must not unwind across the C ABI boundary.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kg_client_call_owned(
    client: *mut kg_client_t,
    endpoint: kg_bytes_view_t,
    params_json: kg_bytes_view_t,
    completion: kg_owned_completion_t,
    user_data: *mut c_void,
) -> kg_request_id_t {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(completion) = completion else {
            return 0;
        };
        let Some(handle) = find_client(client) else {
            return 0;
        };
        // SAFETY: The caller guarantees both views for this call.
        let inputs = unsafe { parse_call_inputs(endpoint, params_json) };
        let Some((request_id, cancellation)) = handle.register_request() else {
            return 0;
        };
        let Ok(runtime) = runtime() else {
            handle.finish_request(request_id);
            return 0;
        };
        let user_data = user_data as usize;
        runtime.spawn(run_request_owned(
            handle,
            request_id,
            inputs,
            cancellation,
            completion,
            user_data,
        ));
        request_id
    }))
    .unwrap_or(0)
}

/// Export the current session as owned UTF-8 JSON.
///
/// Both outputs are initialized. On success `out_session` must be released
/// with [`kg_owned_bytes_free`]. On failure the same rule applies to
/// `out_error` when it is non-empty.
///
/// # Safety
///
/// `client` must be null or an opaque value returned by this ABI. The output
/// pointers must be null or valid writable pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kg_client_export_session(
    client: *mut kg_client_t,
    out_session: *mut kg_owned_bytes_t,
    out_error: *mut kg_owned_bytes_t,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: The caller contract requires valid output pointers.
        unsafe { initialize_owned_output(out_session) };
        // SAFETY: The caller contract requires valid output pointers.
        unsafe { initialize_owned_output(out_error) };
        let result = export_session(client, out_session);
        match result {
            Ok(()) => KG_STATUS_OK,
            Err(error) => {
                // SAFETY: Initialized above and required writable by contract.
                unsafe { write_error(out_error, &error) };
                error_status(&error)
            }
        }
    }))
    .unwrap_or(KG_ERROR_INTERNAL)
}

/// Cancel a pending request. Unknown and already-completed IDs are ignored.
///
/// # Safety
///
/// `client` must be either null or a handle previously returned by this ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kg_request_cancel(client: *mut kg_client_t, request_id: kg_request_id_t) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(handle) = find_client(client) {
            handle.cancel(request_id);
        }
    }));
}

/// Release a client and cancel its outstanding requests.
///
/// Repeated release of the same opaque value is a safe no-op.
///
/// # Safety
///
/// `client` must be either null or an opaque value returned by this ABI; it is
/// never dereferenced by Rust.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kg_client_free(client: *mut kg_client_t) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let client_id = client as usize;
        if client_id == 0 {
            return;
        }
        let handle = lock(clients()).remove(&client_id);
        if let Some(handle) = handle {
            handle.close();
        }
    }));
}

/// Release bytes returned through an owned output structure.
///
/// Repeated release with the same unmodified structure is a safe no-op.
///
/// # Safety
///
/// `bytes` must be empty or an unmodified value produced by this ABI. Its
/// `capacity` field is an opaque allocation token, not caller-owned capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kg_owned_bytes_free(bytes: kg_owned_bytes_t) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if bytes.capacity == 0 {
            return;
        }
        let mut allocations = lock(owned_bytes());
        let should_remove = allocations.get(&bytes.capacity).is_some_and(|allocation| {
            allocation.pointer == bytes.ptr as usize && allocation.bytes.len() == bytes.len
        });
        if should_remove {
            allocations.remove(&bytes.capacity);
        }
    }));
}

fn client_new(
    config_json: kg_bytes_view_t,
    out_client: *mut *mut kg_client_t,
) -> Result<(), Error> {
    if out_client.is_null() {
        return Err(invalid("out_client", "must not be null"));
    }
    // SAFETY: Forwarded from `kg_client_new` after caller contract validation.
    let bytes = unsafe { read_view(config_json) }?;
    let config: FfiConfig = serde_json::from_slice(bytes)
        .map_err(|_| invalid("config_json", "must be valid UTF-8 JSON"))?;
    let timeout_ms = config.timeout_ms.unwrap_or(30_000);
    if timeout_ms == 0 {
        return Err(invalid("timeout_ms", "must be greater than zero"));
    }
    let core_config = ClientConfig {
        platform: config.platform.into(),
        timeout: Duration::from_millis(timeout_ms),
        proxy: config.proxy,
        user_agent: config.user_agent,
    };
    let client = Client::new(core_config, config.session)?;
    let handle = Arc::new(ClientHandle {
        client,
        next_request_id: AtomicU64::new(1),
        state: Mutex::new(ClientState::default()),
    });
    let client_id = next_nonzero_usize(&NEXT_CLIENT_ID);
    lock(clients()).insert(client_id, handle);
    // SAFETY: Non-null and writable by `kg_client_new` contract.
    unsafe { out_client.write(client_id as *mut kg_client_t) };
    Ok(())
}

async fn run_request(
    handle: Arc<ClientHandle>,
    request_id: kg_request_id_t,
    inputs: Result<(EndpointId, Value), Error>,
    cancellation: oneshot::Receiver<()>,
    completion: unsafe extern "C" fn(kg_request_id_t, i32, kg_bytes_view_t, *mut c_void),
    user_data: usize,
) {
    let (status, payload) = request_payload(handle, request_id, inputs, cancellation).await;
    let view = kg_bytes_view_t {
        ptr: payload.as_ptr(),
        len: payload.len(),
    };
    // No Rust mutex is held. `payload` remains alive until callback returns.
    // SAFETY: The caller promised a valid callback and user-data lifetime.
    unsafe { completion(request_id, status, view, user_data as *mut c_void) };
}

async fn run_request_owned(
    handle: Arc<ClientHandle>,
    request_id: kg_request_id_t,
    inputs: Result<(EndpointId, Value), Error>,
    cancellation: oneshot::Receiver<()>,
    completion: unsafe extern "C" fn(kg_request_id_t, i32, kg_owned_bytes_t, *mut c_void),
    user_data: usize,
) {
    let (status, payload) = request_payload(handle, request_id, inputs, cancellation).await;
    let owned = allocate_owned(payload);
    // Ownership transfers to the callback recipient. No Rust mutex is held.
    // SAFETY: The caller promised a valid callback and user-data lifetime.
    unsafe { completion(request_id, status, owned, user_data as *mut c_void) };
}

async fn request_payload(
    handle: Arc<ClientHandle>,
    request_id: kg_request_id_t,
    inputs: Result<(EndpointId, Value), Error>,
    mut cancellation: oneshot::Receiver<()>,
) -> (i32, Vec<u8>) {
    let operation = async {
        let (endpoint, params) = inputs?;
        tokio::select! {
            result = handle.client.call_raw(endpoint, params) => result.map(|response| json!(response)),
            _ = &mut cancellation => Err(Error::Cancelled),
        }
    };
    let outcome = AssertUnwindSafe(operation).catch_unwind().await;
    handle.finish_request(request_id);
    match outcome {
        Ok(Ok(value)) => (KG_STATUS_OK, serde_json::to_vec(&value).unwrap_or_default()),
        Ok(Err(error)) => (error_status(&error), error_payload(&error)),
        Err(_) => (
            KG_ERROR_INTERNAL,
            br#"{"kind":"internal","message":"internal error"}"#.to_vec(),
        ),
    }
}

unsafe fn parse_call_inputs(
    endpoint: kg_bytes_view_t,
    params_json: kg_bytes_view_t,
) -> Result<(EndpointId, Value), Error> {
    // SAFETY: Forwarded from `kg_client_call` under its caller contract.
    let endpoint = unsafe { read_view(endpoint) }?;
    let endpoint = std::str::from_utf8(endpoint)
        .map_err(|_| invalid("endpoint", "must be UTF-8"))?
        .parse()?;
    // SAFETY: Forwarded from `kg_client_call` under its caller contract.
    let params = unsafe { read_view(params_json) }?;
    let params = if params.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(params)
            .map_err(|_| invalid("params_json", "must be valid UTF-8 JSON"))?
    };
    Ok((endpoint, params))
}

unsafe fn read_view<'a>(view: kg_bytes_view_t) -> Result<&'a [u8], Error> {
    if view.len == 0 {
        return Ok(&[]);
    }
    if view.ptr.is_null() {
        return Err(invalid("bytes.ptr", "must not be null when len is nonzero"));
    }
    // SAFETY: Required by the public FFI caller contract and checked for null.
    Ok(unsafe { std::slice::from_raw_parts(view.ptr, view.len) })
}

unsafe fn initialize_outputs(out_client: *mut *mut kg_client_t, out_error: *mut kg_owned_bytes_t) {
    if !out_client.is_null() {
        // SAFETY: Required writable by the caller contract.
        unsafe { out_client.write(ptr::null_mut()) };
    }
    if !out_error.is_null() {
        // SAFETY: Required writable by the caller contract.
        unsafe { out_error.write(kg_owned_bytes_t::default()) };
    }
}

unsafe fn initialize_owned_output(output: *mut kg_owned_bytes_t) {
    if !output.is_null() {
        // SAFETY: Required writable by the caller contract.
        unsafe { output.write(kg_owned_bytes_t::default()) };
    }
}

fn export_session(
    client: *mut kg_client_t,
    out_session: *mut kg_owned_bytes_t,
) -> Result<(), Error> {
    if out_session.is_null() {
        return Err(invalid("out_session", "must not be null"));
    }
    let handle = find_client(client).ok_or_else(|| invalid("client", "is not valid"))?;
    let json =
        serde_json::to_vec(&handle.client.session_snapshot()).map_err(|_| Error::Internal)?;
    // SAFETY: Checked for null above and required writable by the ABI contract.
    unsafe { out_session.write(allocate_owned(json)) };
    Ok(())
}

unsafe fn write_error(out_error: *mut kg_owned_bytes_t, error: &Error) {
    if out_error.is_null() {
        return;
    }
    let owned = allocate_owned(error_payload(error));
    // SAFETY: Required writable by the `kg_client_new` caller contract.
    unsafe { out_error.write(owned) };
}

fn allocate_owned(bytes: Vec<u8>) -> kg_owned_bytes_t {
    if bytes.is_empty() {
        return kg_owned_bytes_t::default();
    }
    let allocation_id = next_nonzero_usize(&NEXT_ALLOCATION_ID);
    let mut bytes = bytes.into_boxed_slice();
    let result = kg_owned_bytes_t {
        ptr: bytes.as_mut_ptr(),
        len: bytes.len(),
        capacity: allocation_id,
    };
    lock(owned_bytes()).insert(
        allocation_id,
        OwnedAllocation {
            pointer: result.ptr as usize,
            bytes,
        },
    );
    result
}

fn error_status(error: &Error) -> i32 {
    match error {
        Error::InvalidArgument { .. } => KG_ERROR_INVALID_ARGUMENT,
        Error::Transport { .. } => KG_ERROR_TRANSPORT,
        Error::Timeout => KG_ERROR_TIMEOUT,
        Error::Cancelled => KG_ERROR_CANCELLED,
        Error::Decode => KG_ERROR_DECODE,
        Error::Crypto { .. } => KG_ERROR_CRYPTO,
        Error::Upstream { .. } => KG_ERROR_UPSTREAM,
        Error::VerificationRequired { .. } => KG_ERROR_VERIFICATION_REQUIRED,
        Error::UnsupportedEndpoint { .. } => KG_ERROR_UNSUPPORTED_ENDPOINT,
        _ => KG_ERROR_INTERNAL,
    }
}

fn error_payload(error: &Error) -> Vec<u8> {
    let payload = match error {
        Error::InvalidArgument { field, message } => {
            json!({ "kind": "invalid_argument", "message": message, "field": field })
        }
        Error::Transport { retryable } => json!({
            "kind": "transport",
            "message": error.to_string(),
            "retryable": retryable
        }),
        Error::Timeout => json!({ "kind": "timeout", "message": error.to_string() }),
        Error::Cancelled => json!({ "kind": "cancelled", "message": error.to_string() }),
        Error::Decode => json!({ "kind": "decode", "message": error.to_string() }),
        Error::Crypto { operation } => json!({
            "kind": "crypto",
            "message": error.to_string(),
            "operation": operation
        }),
        Error::Upstream {
            code,
            message,
            body,
        } => json!({
            "kind": "upstream",
            "message": message,
            "code": code,
            "body": body
        }),
        Error::VerificationRequired {
            ssa_code,
            challenge,
        } => json!({
            "kind": "verification_required",
            "message": error.to_string(),
            "ssa_code": ssa_code,
            "challenge": challenge
        }),
        Error::UnsupportedEndpoint { endpoint } => json!({
            "kind": "unsupported_endpoint",
            "message": error.to_string(),
            "endpoint": endpoint
        }),
        _ => json!({ "kind": "internal", "message": "internal error" }),
    };
    serde_json::to_vec(&payload)
        .unwrap_or_else(|_| br#"{"kind":"internal","message":"internal error"}"#.to_vec())
}

fn invalid(field: &str, message: &str) -> Error {
    Error::InvalidArgument {
        field: field.into(),
        message: message.into(),
    }
}

fn find_client(client: *mut kg_client_t) -> Option<Arc<ClientHandle>> {
    let client_id = client as usize;
    (client_id != 0)
        .then(|| lock(clients()).get(&client_id).cloned())
        .flatten()
}

fn clients() -> &'static Mutex<HashMap<usize, Arc<ClientHandle>>> {
    CLIENTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn owned_bytes() -> &'static Mutex<HashMap<usize, OwnedAllocation>> {
    OWNED_BYTES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn runtime() -> Result<&'static tokio::runtime::Runtime, Error> {
    if let Some(runtime) = RUNTIME.get() {
        return Ok(runtime);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("kugou-ffi")
        .build()
        .map_err(|_| Error::Internal)?;
    let _ = RUNTIME.set(runtime);
    RUNTIME.get().ok_or(Error::Internal)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn next_nonzero_usize(counter: &AtomicUsize) -> usize {
    loop {
        let value = counter.fetch_add(1, Ordering::Relaxed);
        if value != 0 {
            return value;
        }
    }
}

fn next_nonzero_u64(counter: &AtomicU64) -> u64 {
    loop {
        let value = counter.fetch_add(1, Ordering::Relaxed);
        if value != 0 {
            return value;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{ptr, sync::Arc, time::Duration};

    use super::{
        ClientHandle, ClientState, KG_ERROR_CANCELLED, KG_ERROR_INVALID_ARGUMENT, KG_STATUS_OK,
        kg_abi_version, kg_bytes_view_t, kg_client_export_session, kg_client_free, kg_client_new,
        kg_client_t, kg_owned_bytes_free, kg_owned_bytes_t, run_request,
    };
    use async_trait::async_trait;
    use kugou_api::{
        Client, ClientConfig, EndpointId, Error, PreparedRequest, Session, Transport,
        TransportResponse, protocol::clock::FixedClock,
    };

    fn view(bytes: &[u8]) -> kg_bytes_view_t {
        kg_bytes_view_t {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        }
    }

    #[test]
    fn abi_version_is_two() {
        assert_eq!(kg_abi_version(), 2);
    }

    #[test]
    fn creates_and_releases_opaque_client_repeatedly() {
        let mut client: *mut kg_client_t = ptr::null_mut();
        let mut error = kg_owned_bytes_t::default();
        // SAFETY: All views and outputs are valid for the call.
        let status = unsafe { kg_client_new(view(b"{}"), &raw mut client, &raw mut error) };
        assert_eq!(status, KG_STATUS_OK);
        assert!(!client.is_null());
        assert!(error.ptr.is_null());
        // SAFETY: The opaque value came from this ABI; repetition is supported.
        unsafe {
            kg_client_free(client);
            kg_client_free(client);
        }
    }

    #[test]
    fn returns_owned_json_error_and_repeated_free_is_safe() {
        let mut client: *mut kg_client_t = ptr::null_mut();
        let mut error = kg_owned_bytes_t::default();
        // SAFETY: All views and outputs are valid for the call.
        let status = unsafe { kg_client_new(view(b"{"), &raw mut client, &raw mut error) };
        assert_eq!(status, KG_ERROR_INVALID_ARGUMENT);
        assert!(client.is_null());
        assert!(!error.ptr.is_null());
        // SAFETY: The bytes came from this ABI; repetition is supported.
        unsafe {
            kg_owned_bytes_free(error);
            kg_owned_bytes_free(error);
        }
    }

    #[test]
    fn exports_owned_session_json() {
        let mut client: *mut kg_client_t = ptr::null_mut();
        let mut error = kg_owned_bytes_t::default();
        // SAFETY: All views and outputs are valid for the call.
        let status = unsafe { kg_client_new(view(b"{}"), &raw mut client, &raw mut error) };
        assert_eq!(status, KG_STATUS_OK);

        let mut session = kg_owned_bytes_t::default();
        // SAFETY: The client and writable outputs satisfy the ABI contract.
        let status = unsafe { kg_client_export_session(client, &raw mut session, &raw mut error) };
        assert_eq!(status, KG_STATUS_OK);
        assert!(!session.ptr.is_null());
        // SAFETY: The export owns readable bytes until they are freed below.
        let bytes = unsafe { std::slice::from_raw_parts(session.ptr, session.len) };
        let value: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        assert!(value["mid"].as_str().is_some_and(|mid| !mid.is_empty()));

        // SAFETY: Both handles were returned by this ABI.
        unsafe {
            kg_owned_bytes_free(session);
            kg_client_free(client);
        }
    }

    struct PendingTransport;

    #[async_trait]
    impl Transport for PendingTransport {
        async fn execute(&self, _request: PreparedRequest) -> Result<TransportResponse, Error> {
            std::future::pending().await
        }
    }

    unsafe extern "C" fn cancellation_completion(
        _request_id: u64,
        status: i32,
        _payload: kg_bytes_view_t,
        user_data: *mut std::ffi::c_void,
    ) {
        // SAFETY: The test passes ownership of exactly one boxed sender to the
        // exactly-once completion callback.
        let sender = unsafe { Box::from_raw(user_data.cast::<std::sync::mpsc::Sender<i32>>()) };
        sender.send(status).unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cancellation_completes_without_network_access() {
        let client = Client::with_transport_and_clock(
            ClientConfig::default(),
            Session {
                mid: "fixture-mid".into(),
                ..Session::default()
            },
            Arc::new(PendingTransport),
            Arc::new(FixedClock::from_millis(1_700_000_000_000)),
        );
        let handle = Arc::new(ClientHandle {
            client,
            next_request_id: std::sync::atomic::AtomicU64::new(1),
            state: std::sync::Mutex::new(ClientState::default()),
        });
        let (request_id, cancellation) = handle.register_request().unwrap();
        let (sender, receiver) = std::sync::mpsc::channel::<i32>();
        let user_data: *mut std::ffi::c_void = Box::into_raw(Box::new(sender)).cast();
        tokio::spawn(run_request(
            Arc::clone(&handle),
            request_id,
            Ok((EndpointId::ServerNow, serde_json::json!({}))),
            cancellation,
            cancellation_completion,
            user_data as usize,
        ));

        handle.cancel(request_id);
        let status = receiver.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(status, KG_ERROR_CANCELLED);
    }
}
