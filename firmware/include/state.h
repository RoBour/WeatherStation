#pragma once
#include <math.h>
#include <stdint.h>
#include <string.h>

// Egy mérés. A hiányzó érték NAN.
struct Reading {
    uint32_t ts;    // az állomás órája szerint (másodperc); a szerver az age_s-ből számol
    float t;        // °C
    float rh;       // %
    float p;        // hPa
    float vbat;     // V
    float vsol;     // V
};

// Rögzített méretű gyűrűs puffer; teli állapotban a legrégebbi elem esik ki.
// Konstruktor nélküli aggregátum, hogy RTC memóriában (RTC_DATA_ATTR) élhessen.
template <typename T, uint16_t N>
struct RingBuffer {
    T items[N];
    uint16_t head;    // a legrégebbi elem indexe
    uint16_t count;
    uint32_t dropped; // túlcsordulás miatt eldobott elemek száma

    static constexpr uint16_t capacity() { return N; }
    uint16_t size() const { return count; }
    bool full() const { return count == N; }
    void clear() { head = 0; count = 0; }

    // false, ha egy régi elemet el kellett dobni
    bool push(const T& v) {
        bool dropped_one = false;
        if (count == N) {
            head = (head + 1) % N;
            --count;
            ++dropped;
            dropped_one = true;
        }
        items[(head + count) % N] = v;
        ++count;
        return !dropped_one;
    }

    // 0 = legrégebbi
    const T& at(uint16_t i) const { return items[(head + i) % N]; }

    // az első n elem eltávolítása (sikeres küldés után)
    void dropFront(uint16_t n) {
        if (n > count) n = count;
        head = (head + n) % N;
        count -= n;
    }
};

constexpr uint32_t STATE_MAGIC = 0x57530001;  // "WS" + verzió; szerkezetváltáskor növelni
constexpr uint16_t BUFFER_CAPACITY = 48;      // 5 perces méréssel ~4 óra

// Hibajelzők (bitmaszk) – a szerver "errors" listájába kerülnek
enum ErrorFlag : uint32_t {
    ERR_NO_SENSOR = 1u << 0,
    ERR_SENSOR_READ = 1u << 1,
    ERR_NO_DISPLAY = 1u << 2,
    ERR_WIFI = 1u << 3,
    ERR_HTTP = 1u << 4,
    ERR_BUFFER_OVERFLOW = 1u << 5,
};

// A mélyalvást túlélő állapot (RTC lassú memória, ~8 KB)
struct RtcState {
    uint32_t magic;
    uint32_t bootCount;
    uint32_t nextMeasureTs;
    uint32_t lastSendTs;
    uint32_t measureIntervalS;
    uint32_t sendIntervalS;
    uint32_t lastWakeMs;     // az előző ébrenlét hossza
    uint32_t lastErrors;     // az előző ébrenlét hibái (a következő küldésben is látszanak)
    uint8_t wifiChannel;
    uint8_t wifiBssid[6];
    bool wifiCacheValid;
    int8_t lastRssi;
    bool timeSynced;
    uint8_t sensorAddr;
    uint8_t sensorChipId;
    RingBuffer<Reading, BUFFER_CAPACITY> buffer;
};
