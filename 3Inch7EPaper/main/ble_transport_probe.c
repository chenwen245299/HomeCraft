#include "ble_transport_probe.h"
#include "host/ble_hs.h"
#include "host/ble_gap.h"

// ESP-IDF 6.1 exports this connection iterator but omits its declaration from
// ble_gap.h. Its callback type is public; the implementation requires the host
// lock. Keep this compatibility shim isolated and recheck it when updating IDF.
extern void ble_hs_lock(void);
extern void ble_hs_unlock(void);
extern void ble_gap_conn_foreach_handle(ble_gap_conn_foreach_handle_fn *cb,void *arg);
static int count_connection(uint16_t handle,void *arg)
{
    (void)handle;++*(unsigned *)arg;return 0;
}
void ble_transport_probe(ble_transport_probe_t *out)
{
    *out=(ble_transport_probe_t){0};
    out->enabled=ble_hs_is_enabled();out->synced=out->enabled && ble_hs_synced();
    if(!out->synced)return;
    ble_hs_lock();ble_gap_conn_foreach_handle(count_connection,&out->connections);ble_hs_unlock();
    out->advertising=ble_gap_adv_active();
}
// The GAP calls below take the host lock themselves: never call them with it held.
int ble_transport_request_data_params(uint16_t handle)
{
    if(!ble_hs_synced())return BLE_HS_ENOTSYNCED;
    const struct ble_gap_upd_params params={.itvl_min=BLE_DATA_ITVL_MIN,.itvl_max=BLE_DATA_ITVL_MAX,
     .latency=BLE_DATA_LATENCY,.supervision_timeout=BLE_DATA_TIMEOUT};
    return ble_gap_update_params(handle,&params);
}
bool ble_transport_params(uint16_t handle,uint16_t out[3])
{
    struct ble_gap_conn_desc desc;
    if(!ble_hs_synced()||ble_gap_conn_find(handle,&desc))return false;
    out[0]=desc.conn_itvl;out[1]=desc.conn_latency;out[2]=desc.supervision_timeout;return true;
}
int ble_transport_terminate(uint16_t handle)
{
    if(!ble_hs_synced())return BLE_HS_ENOTSYNCED;
    return ble_gap_terminate(handle,BLE_ERR_REM_USER_CONN_TERM);
}
