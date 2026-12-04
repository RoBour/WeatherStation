#pragma once
#include <stdint.h>

#include "state.h"

enum class SensorKind : uint8_t { None, BME280, BMP280 };

const char* sensorKindName(SensorKind k);

// A BME280/BMP280 keresése a 0x76 és 0x77 címen, chip ID alapján.
// A Wire-nek már futnia kell.
SensorKind sensorsBegin(uint8_t& addrOut, uint8_t& chipIdOut);

// Egy forced-mode mérés + ADC-k. A hiányzó érték NAN.
// Hibánál beállítja az errors megfelelő bitjét.
Reading sensorsMeasure(uint32_t ts, uint32_t& errors);

// Az I2C buszon válaszoló címek kiírása (csak naplózáshoz)
void i2cScanToLog();

bool i2cProbe(uint8_t addr);
