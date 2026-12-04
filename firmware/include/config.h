#pragma once
#include <Arduino.h>

// Fordítási kapcsolók (platformio.ini build_flags írja felül)
#ifndef WS_FW_VERSION
#define WS_FW_VERSION "0.0.0-dev"
#endif
#ifndef WS_SERIAL_LOG
#define WS_SERIAL_LOG 0
#endif
#ifndef WS_HAS_PERIPH_EN
#define WS_HAS_PERIPH_EN 1
#endif
#ifndef WS_MEASURE_INTERVAL_S
#define WS_MEASURE_INTERVAL_S 300
#endif
#ifndef WS_SEND_INTERVAL_S
#define WS_SEND_INTERVAL_S 600
#endif
#ifndef WS_SLEEPTEST
#define WS_SLEEPTEST 0
#endif

#if __has_include("secrets.h")
#include "secrets.h"
#else
#include "secrets.example.h"
#endif

namespace cfg {

// Lábkiosztás – docs/RENDSZERTERV.md 3.2
constexpr int PIN_SDA = 21;
constexpr int PIN_SCL = 22;
constexpr int PIN_PERIPH_EN = 32;          // P-FET kapu, aktív alacsony (100 k felhúzás a nyákon)
constexpr gpio_num_t PIN_BUTTON = GPIO_NUM_33;  // GND felé zár, ext0 ébresztés
constexpr int PIN_VBAT_ADC = 35;
constexpr int PIN_VSOL_ADC = 34;

// Feszültségosztók: (R_felső + R_alsó) / R_alsó
constexpr float VBAT_DIVIDER = 2.0f;                           // 1 M / 1 M
constexpr float VSOL_DIVIDER = (1000.0f + 470.0f) / 470.0f;    // 1 M / 470 k
constexpr uint32_t ADC_MIN_VALID_MV = 50;  // ez alatt "nincs bekötve"

constexpr uint8_t OLED_ADDR = 0x3C;
constexpr uint32_t I2C_HZ = 100000;

// Időzítés
constexpr uint32_t MEASURE_INTERVAL_S = WS_MEASURE_INTERVAL_S;
constexpr uint32_t SEND_INTERVAL_S = WS_SEND_INTERVAL_S;
constexpr uint32_t MIN_INTERVAL_S = 30;
constexpr uint32_t MAX_INTERVAL_S = 86400;
constexpr uint32_t DISPLAY_ON_MS = 30000;
constexpr uint32_t PERIPH_SETTLE_MS = 20;
constexpr uint32_t WIFI_CACHED_TIMEOUT_MS = 3000;  // eltárolt csatorna + BSSID
constexpr uint32_t WIFI_TIMEOUT_MS = 8000;         // összesen
constexpr uint32_t HTTP_TIMEOUT_MS = 5000;

constexpr const char* TZ_INFO = "CET-1CEST,M3.5.0,M10.5.0/3";  // Europe/Budapest

}  // namespace cfg
