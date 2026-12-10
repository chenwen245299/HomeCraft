#pragma once
#include <stdbool.h>
#include <stdint.h>
typedef struct {bool enabled,synced,advertising;unsigned connections;} ble_transport_probe_t;
void ble_transport_probe(ble_transport_probe_t *out);
// The data link's connection parameters, requested by this board once it is authenticated.
// 150-165 ms, peripheral latency 2, 4 s supervision: within Apple's accessory guidelines
// (interval min a multiple of 15 ms, max >= min + 15 ms, max * (latency + 1) <= 2 s and
// three times that below the supervision timeout, timeout 2-6 s).
#define BLE_DATA_ITVL_MIN 120
#define BLE_DATA_ITVL_MAX 132
#define BLE_DATA_LATENCY 2
#define BLE_DATA_TIMEOUT 400
int ble_transport_request_data_params(uint16_t handle);
// Actual interval (1.25 ms units), latency and supervision timeout (10 ms units); false if gone.
bool ble_transport_params(uint16_t handle,uint16_t out[3]);
int ble_transport_terminate(uint16_t handle);
