#pragma once
#include "config.h"

#if WS_SERIAL_LOG
#define LOG(...) Serial.printf(__VA_ARGS__)
#else
#define LOG(...) \
    do {         \
    } while (0)
#endif
