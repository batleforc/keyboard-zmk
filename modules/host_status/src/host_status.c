/*
 * Host status GATT service: publishes the active layer state to the host.
 *
 * Value layout (protocol version 1):
 *   [0]     protocol version (1)
 *   [1]     index of the highest active layer (0-based, keymap order)
 *   [2..5]  bitmask of active layers by index, u32 little-endian
 *   [6]     flags: bit0 = Caps Word active, bit7 = Caps Word state unknown
 *   [7..]   UTF-8 display name of the highest active layer, no NUL, <= 32 bytes
 *
 * SPDX-License-Identifier: MIT
 */

#include <string.h>

#include <zephyr/kernel.h>
#include <zephyr/sys/byteorder.h>
#include <zephyr/bluetooth/bluetooth.h>
#include <zephyr/bluetooth/conn.h>
#include <zephyr/bluetooth/gatt.h>
#include <zephyr/bluetooth/uuid.h>
#include <zephyr/logging/log.h>

#include <zmk/event_manager.h>
#include <zmk/events/layer_state_changed.h>
#include <zmk/keymap.h>

LOG_MODULE_REGISTER(zmk_host_status, CONFIG_ZMK_LOG_LEVEL);

#define HOST_STATUS_PROTOCOL_VERSION 1

#define HOST_STATUS_FLAG_CAPS_WORD BIT(0)
#define HOST_STATUS_FLAG_CAPS_WORD_UNKNOWN BIT(7)

#define HOST_STATUS_HEADER_LEN 7
#define HOST_STATUS_NAME_MAX_LEN 32
#define HOST_STATUS_VALUE_MAX_LEN (HOST_STATUS_HEADER_LEN + HOST_STATUS_NAME_MAX_LEN)

/* 7a4e0001-d5c3-4b6a-9f27-3c1e8b5d2a10 */
#define HOST_STATUS_SERVICE_UUID                                                                   \
    BT_UUID_128_ENCODE(0x7a4e0001, 0xd5c3, 0x4b6a, 0x9f27, 0x3c1e8b5d2a10)
/* 7a4e0002-d5c3-4b6a-9f27-3c1e8b5d2a10 */
#define HOST_STATUS_LAYER_CHRC_UUID                                                                \
    BT_UUID_128_ENCODE(0x7a4e0002, 0xd5c3, 0x4b6a, 0x9f27, 0x3c1e8b5d2a10)

BUILD_ASSERT(ZMK_KEYMAP_LAYERS_LEN <= 32, "host status layer bitmask is limited to 32 layers");

/* Length of the longest prefix of s (at most max bytes) that does not split a UTF-8 sequence. */
static size_t utf8_truncate(const char *s, size_t len, size_t max) {
    if (len <= max) {
        return len;
    }
    size_t cut = max;
    /* Back off while the first dropped byte is a continuation byte (10xxxxxx). */
    while (cut > 0 && (((uint8_t)s[cut]) & 0xC0) == 0x80) {
        cut--;
    }
    return cut;
}

/* Fills buf with the current state, name limited to name_max bytes. Returns the value length. */
static size_t host_status_build(uint8_t *buf, size_t name_max) {
    uint32_t mask = 0;

    for (zmk_keymap_layer_index_t idx = 0; idx < ZMK_KEYMAP_LAYERS_LEN; idx++) {
        zmk_keymap_layer_id_t id = zmk_keymap_layer_index_to_id(idx);
        if (id == ZMK_KEYMAP_LAYER_ID_INVAL) {
            continue;
        }
        if (zmk_keymap_layer_active(id)) {
            mask |= BIT(idx);
        }
    }

    zmk_keymap_layer_index_t highest = zmk_keymap_highest_layer_active();

    const char *name = NULL;
    zmk_keymap_layer_id_t highest_id = zmk_keymap_layer_index_to_id(highest);
    if (highest_id != ZMK_KEYMAP_LAYER_ID_INVAL) {
        name = zmk_keymap_layer_name(highest_id);
    }

    buf[0] = HOST_STATUS_PROTOCOL_VERSION;
    buf[1] = highest;
    sys_put_le32(mask, &buf[2]);
    /* ZMK v0.3 raises no event for Caps Word state and exposes no getter. */
    buf[6] = HOST_STATUS_FLAG_CAPS_WORD_UNKNOWN;

    size_t name_len = 0;
    if (name != NULL) {
        name_len = utf8_truncate(name, strnlen(name, HOST_STATUS_NAME_MAX_LEN + 1),
                                 MIN(name_max, HOST_STATUS_NAME_MAX_LEN));
        memcpy(&buf[HOST_STATUS_HEADER_LEN], name, name_len);
    }

    return HOST_STATUS_HEADER_LEN + name_len;
}

static ssize_t host_status_read(struct bt_conn *conn, const struct bt_gatt_attr *attr, void *buf,
                                uint16_t len, uint16_t offset) {
    uint8_t value[HOST_STATUS_VALUE_MAX_LEN];
    size_t value_len = host_status_build(value, HOST_STATUS_NAME_MAX_LEN);

    return bt_gatt_attr_read(conn, attr, buf, len, offset, value, value_len);
}

static void host_status_notify_work_cb(struct k_work *work);
static K_WORK_DEFINE(host_status_notify_work, host_status_notify_work_cb);

static void host_status_ccc_changed(const struct bt_gatt_attr *attr, uint16_t value) {
    ARG_UNUSED(attr);
    bool enabled = (value == BT_GATT_CCC_NOTIFY);

    LOG_DBG("host status notifications %s", enabled ? "enabled" : "disabled");
    if (enabled) {
        /* Push the current state right away to the new subscriber. */
        k_work_submit(&host_status_notify_work);
    }
}

BT_GATT_SERVICE_DEFINE(host_status_svc,
                       BT_GATT_PRIMARY_SERVICE(BT_UUID_DECLARE_128(HOST_STATUS_SERVICE_UUID)),
                       BT_GATT_CHARACTERISTIC(BT_UUID_DECLARE_128(HOST_STATUS_LAYER_CHRC_UUID),
                                              BT_GATT_CHRC_READ | BT_GATT_CHRC_NOTIFY,
                                              BT_GATT_PERM_READ_ENCRYPT, host_status_read, NULL,
                                              NULL),
                       BT_GATT_CCC(host_status_ccc_changed,
                                   BT_GATT_PERM_READ_ENCRYPT | BT_GATT_PERM_WRITE_ENCRYPT));

/* attrs[0] = service, attrs[1] = characteristic declaration, attrs[2] = value */
#define HOST_STATUS_VALUE_ATTR (&host_status_svc.attrs[2])

static void host_status_notify_conn(struct bt_conn *conn, void *user_data) {
    ARG_UNUSED(user_data);

    struct bt_conn_info info;
    if (bt_conn_get_info(conn, &info) < 0 || info.state != BT_CONN_STATE_CONNECTED) {
        return;
    }

    /* Only connections that enabled notifications (the host, not the split peripheral). */
    if (!bt_gatt_is_subscribed(conn, HOST_STATUS_VALUE_ATTR, BT_GATT_CCC_NOTIFY)) {
        return;
    }

    /* A notification carries at most ATT_MTU - 3 bytes; shorten the name if needed. */
    uint16_t payload_max = bt_gatt_get_mtu(conn) - 3;
    size_t name_max =
        payload_max > HOST_STATUS_HEADER_LEN ? payload_max - HOST_STATUS_HEADER_LEN : 0;

    uint8_t value[HOST_STATUS_VALUE_MAX_LEN];
    size_t value_len = host_status_build(value, name_max);

    int err = bt_gatt_notify(conn, HOST_STATUS_VALUE_ATTR, value, value_len);
    if (err < 0 && err != -ENOTCONN) {
        LOG_DBG("host status notify failed (%d)", err);
    }
}

static void host_status_notify_work_cb(struct k_work *work) {
    ARG_UNUSED(work);
    bt_conn_foreach(BT_CONN_TYPE_LE, host_status_notify_conn, NULL);
}

static int host_status_listener(const zmk_event_t *eh) {
    if (as_zmk_layer_state_changed(eh) != NULL) {
        /* Coalesces bursts: a pending work item is not queued twice. */
        k_work_submit(&host_status_notify_work);
    }
    return ZMK_EV_EVENT_BUBBLE;
}

ZMK_LISTENER(host_status, host_status_listener);
ZMK_SUBSCRIPTION(host_status, zmk_layer_state_changed);
