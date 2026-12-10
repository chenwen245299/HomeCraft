idf_component_register(SRCS "main.c" "ble_link.c" "ble_advertising.c" "ble_recovery.c" "ble_transport_probe.c" "color_canvas.c" "dashboard.c" "fonts.c" "logos.c" "icons.c" "lunar.c" "privacy.c" "usage.c" "protocol.c"
 INCLUDE_DIRS "." "../config" REQUIRES esp_psram spi_flash e1002_display esp_driver_gpio esp_driver_i2c esp_adc esp_timer esp_event esp_pm esp_hw_support nvs_flash protocomm bt cjson bootloader_support
 PRIV_REQUIRES esp_app_format)

# Keep IDF 6.1 protocomm callbacks/security; adjust only this board's data advertising interval.
target_link_options(${COMPONENT_LIB} INTERFACE "-Wl,--wrap=ble_gap_adv_start")
