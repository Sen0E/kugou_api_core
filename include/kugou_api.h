#ifndef KUGOU_API_H
#define KUGOU_API_H

#pragma once
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ABI version is independent from the library semantic version. */
uint32_t kg_abi_version(void);

#ifdef __cplusplus
}
#endif

#endif /* KUGOU_API_H */
