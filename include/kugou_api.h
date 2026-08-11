#ifndef KUGOU_API_H
#define KUGOU_API_H

#pragma once
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define KG_STATUS_OK 0
#define KG_ERROR_INVALID_ARGUMENT -1
#define KG_ERROR_TRANSPORT -2
#define KG_ERROR_TIMEOUT -3
#define KG_ERROR_CANCELLED -4
#define KG_ERROR_DECODE -5
#define KG_ERROR_CRYPTO -6
#define KG_ERROR_UPSTREAM -7
#define KG_ERROR_VERIFICATION_REQUIRED -8
#define KG_ERROR_UNSUPPORTED_ENDPOINT -9
#define KG_ERROR_INTERNAL -127

typedef struct kg_client kg_client_t;
typedef uint64_t kg_request_id_t;

typedef struct {
  const uint8_t *ptr;
  size_t len;
} kg_bytes_view_t;

typedef struct {
  uint8_t *ptr;
  size_t len;
  /* Opaque allocation token. Preserve unchanged until free. */
  size_t capacity;
} kg_owned_bytes_t;

/* payload is borrowed and valid only until the callback returns. The callback
 * runs on a Rust worker thread and must marshal UI work to the host thread. */
typedef void (*kg_completion_t)(
    kg_request_id_t request_id,
    int32_t status,
    kg_bytes_view_t payload,
    void *user_data);

/* payload remains owned after this callback returns and must be released with
 * kg_owned_bytes_free. This is suitable for asynchronously delivered foreign
 * runtime callbacks. */
typedef void (*kg_owned_completion_t)(
    kg_request_id_t request_id,
    int32_t status,
    kg_owned_bytes_t payload,
    void *user_data);

/* JSON config fields: platform ("standard"/"lite"), timeout_ms, proxy,
 * user_agent, and optional session. On failure, out_error owns JSON bytes. */
int32_t kg_client_new(
    kg_bytes_view_t config_json,
    kg_client_t **out_client,
    kg_owned_bytes_t *out_error);

/* endpoint and params_json are copied before return. A nonzero request ID
 * schedules exactly one completion callback. Zero means scheduling failed. */
kg_request_id_t kg_client_call(
    kg_client_t *client,
    kg_bytes_view_t endpoint,
    kg_bytes_view_t params_json,
    kg_completion_t completion,
    void *user_data);

/* Owned-payload variant of kg_client_call. A nonzero request ID schedules
 * exactly one callback, and each callback transfers one payload allocation. */
kg_request_id_t kg_client_call_owned(
    kg_client_t *client,
    kg_bytes_view_t endpoint,
    kg_bytes_view_t params_json,
    kg_owned_completion_t completion,
    void *user_data);

/* Export the latest merged Session as UTF-8 JSON. Both outputs are initialized;
 * the non-empty output must be released with kg_owned_bytes_free. */
int32_t kg_client_export_session(
    kg_client_t *client,
    kg_owned_bytes_t *out_session,
    kg_owned_bytes_t *out_error);

/* Cancellation and release are idempotent. Releasing a client cancels all its
 * outstanding requests, which complete with KG_ERROR_CANCELLED. */
void kg_request_cancel(kg_client_t *client, kg_request_id_t request_id);
void kg_client_free(kg_client_t *client);
void kg_owned_bytes_free(kg_owned_bytes_t bytes);

/* ABI version is independent from the library semantic version. */
uint32_t kg_abi_version(void);

#ifdef __cplusplus
}
#endif

#endif /* KUGOU_API_H */
