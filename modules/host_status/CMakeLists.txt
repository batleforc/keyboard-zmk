# Host status GATT service (active layer -> host over BLE).
# Sources are added to the ZMK `app` target so they get ZMK's include paths.
target_sources_ifdef(CONFIG_ZMK_HOST_STATUS app PRIVATE src/host_status.c)
