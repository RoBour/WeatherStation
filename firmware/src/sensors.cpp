#include "sensors.h"

#include <Adafruit_BME280.h>
#include <Adafruit_BMP280.h>
#include <Wire.h>

#include "config.h"
#include "log.h"

namespace {

Adafruit_BME280 bme;
Adafruit_BMP280 bmp(&Wire);
SensorKind kind = SensorKind::None;

constexpr uint8_t REG_CHIP_ID = 0xD0;
constexpr uint8_t CHIP_ID_BME280 = 0x60;
// A BMP280 gyártási változatai: 0x56, 0x57 (minta), 0x58 (sorozat)
bool isBmp280Id(uint8_t id) { return id == 0x56 || id == 0x57 || id == 0x58; }

uint8_t readChipId(uint8_t addr) {
    Wire.beginTransmission(addr);
    Wire.write(REG_CHIP_ID);
    if (Wire.endTransmission(false) != 0) return 0;
    if (Wire.requestFrom(addr, (uint8_t)1) != 1) return 0;
    return Wire.read();
}

float readDividedVoltage(int pin, float ratio) {
    uint32_t sum = 0;
    constexpr int SAMPLES = 16;
    for (int i = 0; i < SAMPLES; ++i) sum += analogReadMilliVolts(pin);
    float mv = (float)sum / SAMPLES;
    if (mv < cfg::ADC_MIN_VALID_MV) return NAN;
    return mv * ratio / 1000.0f;
}

}  // namespace

const char* sensorKindName(SensorKind k) {
    switch (k) {
        case SensorKind::BME280: return "BME280";
        case SensorKind::BMP280: return "BMP280";
        default: return "nincs";
    }
}

bool i2cProbe(uint8_t addr) {
    Wire.beginTransmission(addr);
    return Wire.endTransmission() == 0;
}

void i2cScanToLog() {
    LOG("I2C szkenner:");
    int found = 0;
    for (uint8_t a = 0x08; a < 0x78; ++a) {
        if (i2cProbe(a)) {
            LOG(" 0x%02X", a);
            ++found;
        }
    }
    LOG(found ? "  (%d eszköz)\n" : " nincs eszköz – ellenőrizd az SDA/SCL bekötést!\n", found);
}

SensorKind sensorsBegin(uint8_t& addrOut, uint8_t& chipIdOut) {
    kind = SensorKind::None;
    addrOut = 0;
    chipIdOut = 0;
    const uint8_t addrs[] = {0x76, 0x77};
    for (uint8_t addr : addrs) {
        uint8_t id = readChipId(addr);
        if (id == 0) continue;
        addrOut = addr;
        chipIdOut = id;
        if (id == CHIP_ID_BME280 && bme.begin(addr, &Wire)) {
            bme.setSampling(Adafruit_BME280::MODE_FORCED,
                            Adafruit_BME280::SAMPLING_X1,  // hőmérséklet
                            Adafruit_BME280::SAMPLING_X1,  // nyomás
                            Adafruit_BME280::SAMPLING_X1,  // páratartalom
                            Adafruit_BME280::FILTER_OFF);
            kind = SensorKind::BME280;
            return kind;
        }
        if (isBmp280Id(id) && bmp.begin(addr, id)) {
            bmp.setSampling(Adafruit_BMP280::MODE_FORCED,
                            Adafruit_BMP280::SAMPLING_X1,  // hőmérséklet
                            Adafruit_BMP280::SAMPLING_X1,  // nyomás
                            Adafruit_BMP280::FILTER_OFF);
            kind = SensorKind::BMP280;
            return kind;
        }
        LOG("Ismeretlen chip ID 0x%02X a 0x%02X címen\n", id, addr);
    }
    return kind;
}

Reading sensorsMeasure(uint32_t ts, uint32_t& errors) {
    Reading r;
    r.ts = ts;
    r.t = r.rh = r.p = NAN;

    switch (kind) {
        case SensorKind::BME280:
            if (bme.takeForcedMeasurement()) {
                r.t = bme.readTemperature();
                r.rh = bme.readHumidity();
                r.p = bme.readPressure() / 100.0f;
            } else {
                errors |= ERR_SENSOR_READ;
            }
            break;
        case SensorKind::BMP280:
            if (bmp.takeForcedMeasurement()) {
                r.t = bmp.readTemperature();
                r.p = bmp.readPressure() / 100.0f;
            } else {
                errors |= ERR_SENSOR_READ;
            }
            break;
        default:
            errors |= ERR_NO_SENSOR;
            break;
    }

    r.vbat = readDividedVoltage(cfg::PIN_VBAT_ADC, cfg::VBAT_DIVIDER);
    r.vsol = readDividedVoltage(cfg::PIN_VSOL_ADC, cfg::VSOL_DIVIDER);
    return r;
}
