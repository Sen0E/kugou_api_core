#include "kugou_api.h"

#include <assert.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

static atomic_int callback_done = 0;
static atomic_int owned_callback_done = 0;
static int32_t callback_status = 0;
static int32_t owned_callback_status = 0;

static kg_bytes_view_t view(const char *text) {
  kg_bytes_view_t result = {(const uint8_t *)text, strlen(text)};
  return result;
}

static void completion(kg_request_id_t request_id, int32_t status,
                       kg_bytes_view_t payload, void *user_data) {
  (void)user_data;
  assert(request_id != 0);
  assert(payload.ptr != NULL);
  assert(payload.len != 0);
  callback_status = status;
  atomic_store(&callback_done, 1);
}

static void owned_completion(kg_request_id_t request_id, int32_t status,
                             kg_owned_bytes_t payload, void *user_data) {
  (void)user_data;
  assert(request_id != 0);
  assert(payload.ptr != NULL);
  assert(payload.len != 0);
  owned_callback_status = status;
  kg_owned_bytes_free(payload);
  atomic_store(&owned_callback_done, 1);
}

int main(void) {
  assert(kg_abi_version() == 2);

  kg_client_t *client = NULL;
  kg_owned_bytes_t error = {0};
  int32_t status = kg_client_new(view("{"), &client, &error);
  assert(status == KG_ERROR_INVALID_ARGUMENT);
  assert(client == NULL);
  assert(error.ptr != NULL && error.len != 0);
  kg_owned_bytes_free(error);
  kg_owned_bytes_free(error);

  error = (kg_owned_bytes_t){0};
  status = kg_client_new(view("{}"), &client, &error);
  assert(status == KG_STATUS_OK);
  assert(client != NULL);
  assert(error.ptr == NULL);

  kg_owned_bytes_t session = {0};
  status = kg_client_export_session(client, &session, &error);
  assert(status == KG_STATUS_OK);
  assert(session.ptr != NULL && session.len != 0);
  kg_owned_bytes_free(session);

  kg_request_id_t request_id =
      kg_client_call(client, view("not_registered"), view("{}"), completion, NULL);
  assert(request_id != 0);

  const struct timespec delay = {.tv_sec = 0, .tv_nsec = 10000000};
  for (int i = 0; i < 200 && !atomic_load(&callback_done); ++i) {
    nanosleep(&delay, NULL);
  }
  assert(atomic_load(&callback_done));
  assert(callback_status == KG_ERROR_UNSUPPORTED_ENDPOINT);

  request_id = kg_client_call_owned(client, view("not_registered"), view("{}"),
                                    owned_completion, NULL);
  assert(request_id != 0);
  for (int i = 0; i < 200 && !atomic_load(&owned_callback_done); ++i) {
    nanosleep(&delay, NULL);
  }
  assert(atomic_load(&owned_callback_done));
  assert(owned_callback_status == KG_ERROR_UNSUPPORTED_ENDPOINT);

  kg_request_cancel(client, request_id);
  kg_request_cancel(client, UINT64_MAX);
  kg_client_free(client);
  kg_client_free(client);
  kg_client_free(NULL);

  puts("C ABI harness passed");
  return 0;
}
