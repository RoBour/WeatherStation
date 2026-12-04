// Időjárás-állomás – ESP32 firmware (F0 váz)
//
// Minden ébredés egy teljes ciklus, a setup()-ban fut le, a loop() üres:
//   ébredés (időzítő | gomb | bekapcsolás)
//     -> perifériák be -> mérés -> RTC-pufferbe
//     -> ha esedékes: küldés (vagy próbaüzemben JSON a konzolra)
//     -> gombra / bekapcsoláskor: OLED 30 s
//     -> perifériák ki -> mélyalvás a következő mérésig
// Részletek: docs/RENDSZERTERV.md 4. fejezet, firmware/README.md

#include <Arduino.h>
#include <Wire.h>
#include <driver/rtc_io.h>
#include <esp_sleep.h>
#include <sys/time.h>

#include "config.h"
#include "display.h"
#include "log.h"
#include "sensors.h"
#include "state.h"
#include "uplink.h"

RTC_DATA_ATTR RtcState rtc;

namespace {

uint32_t nowS() { return (uint32_t)time(nullptr); }

int64_t nowUs() {
    struct timeval tv;
    gettimeofday(&tv, nullptr);
    return (int64_t)tv.tv_sec * 1000000LL + tv.tv_usec;
}

const char* wakeName(esp_sleep_wakeup_cause_t c) {
    switch (c) {
        case ESP_SLEEP_WAKEUP_TIMER: return "időzítő";
        case ESP_SLEEP_WAKEUP_EXT0: return "gomb";
        case ESP_SLEEP_WAKEUP_EXT1: return "ext1";
        case ESP_SLEEP_WAKEUP_UNDEFINED: return "bekapcsolás/reset";
        default: return "egyéb";
    }
}

void stateInitIfNeeded() {
    if (rtc.magic == STATE_MAGIC) return;
    memset(&rtc, 0, sizeof rtc);
    rtc.magic = STATE_MAGIC;
    rtc.measureIntervalS = cfg::MEASURE_INTERVAL_S;
    rtc.sendIntervalS = cfg::SEND_INTERVAL_S;
}

void periphOn() {
#if WS_HAS_PERIPH_EN
    pinMode(cfg::PIN_PERIPH_EN, OUTPUT);
    digitalWrite(cfg::PIN_PERIPH_EN, LOW);  // P-FET be
    delay(cfg::PERIPH_SETTLE_MS);
#endif
}

void periphOff() {
    // Az I2C lábak nagyimpedanciásak legyenek, különben a kikapcsolt
    // perifériákat a védődiódáikon át visszatáplálnánk.
    Wire.end();
    pinMode(cfg::PIN_SDA, INPUT);
    pinMode(cfg::PIN_SCL, INPUT);
#if WS_HAS_PERIPH_EN
    pinMode(cfg::PIN_PERIPH_EN, INPUT);  // a 100 k felhúzás kikapcsolva tartja a FET-et
#endif
}

void logReading(const Reading& r) {
    LOG("  T=%.2f °C  RH=%.1f %%  P=%.2f hPa  VBAT=", r.t, r.rh, r.p);
    if (isnan(r.vbat)) LOG("--"); else LOG("%.3f V", r.vbat);
    LOG("  VSOL=");
    if (isnan(r.vsol)) LOG("--\n"); else LOG("%.2f V\n", r.vsol);
}

// A következő ütemezett mérés időpontja; a gombos ébredés nem tolja el.
// Ha az óra ugrott (szerveridő-szinkron) vagy változott az intervallum,
// az ütemezés újraindul a mostani időponttól.
void scheduleNext(uint32_t now, bool coldBoot) {
    const uint32_t iv = rtc.measureIntervalS;
    const int64_t next = rtc.nextMeasureTs;
    const bool offGrid = next == 0 || next + 2LL * iv < (int64_t)now || next > (int64_t)now + iv;
    if (coldBoot || offGrid) {
        rtc.nextMeasureTs = now + iv;
        return;
    }
    while (rtc.nextMeasureTs <= now) rtc.nextMeasureTs += iv;
}

[[noreturn]] void goToSleep() {
    int64_t sleepUs = (int64_t)rtc.nextMeasureTs * 1000000LL - nowUs();
    if (sleepUs < 1000000LL) sleepUs = 1000000LL;

    rtc.lastWakeMs = millis();
    LOG("Ébren: %lu ms. Alvás %.1f s-ig.\n\n", (unsigned long)rtc.lastWakeMs, sleepUs / 1e6);
#if WS_SERIAL_LOG
    Serial.flush();
#endif

    esp_sleep_enable_timer_wakeup((uint64_t)sleepUs);
    // Gomb: GND felé zár. A belső RTC felhúzás a próbapanelhez elég;
    // a nyákon külső 100 k felhúzás is van.
    rtc_gpio_pullup_en(cfg::PIN_BUTTON);
    rtc_gpio_pulldown_dis(cfg::PIN_BUTTON);
    esp_sleep_enable_ext0_wakeup(cfg::PIN_BUTTON, 0);
    esp_deep_sleep_start();
}

#if WS_SLEEPTEST
[[noreturn]] void sleepTest() {
    // Semmi inicializálás: így csak a lap saját alvóárama látszik.
    esp_sleep_enable_timer_wakeup(3600ULL * 1000000ULL);
    esp_deep_sleep_start();
}
#endif

}  // namespace

void setup() {
#if WS_SLEEPTEST
    sleepTest();
#endif

#if WS_SERIAL_LOG
    Serial.begin(115200);
#endif
    setenv("TZ", cfg::TZ_INFO, 1);
    tzset();

    stateInitIfNeeded();
    rtc.bootCount++;
    const esp_sleep_wakeup_cause_t cause = esp_sleep_get_wakeup_cause();
    const bool coldBoot = cause == ESP_SLEEP_WAKEUP_UNDEFINED;
    const bool buttonWake = cause == ESP_SLEEP_WAKEUP_EXT0;
    uint32_t errors = 0;

    if (coldBoot) {
        LOG("\n=== Időjárás-állomás, firmware %s ===\n", WS_FW_VERSION);
        LOG("Mérés: %lu s, küldés: %lu s, PERIPH_EN: %s, %s\n", (unsigned long)rtc.measureIntervalS,
            (unsigned long)rtc.sendIntervalS, WS_HAS_PERIPH_EN ? "igen" : "nem",
            uplinkConfigured() ? "szerver beállítva" : "próbaüzem (nincs szerver)");
    }
    LOG("[#%lu %s] idő=%lu\n", (unsigned long)rtc.bootCount, wakeName(cause), (unsigned long)nowS());

    // --- perifériák, érzékelő ---
    periphOn();
    Wire.begin(cfg::PIN_SDA, cfg::PIN_SCL, cfg::I2C_HZ);
    if (coldBoot) i2cScanToLog();

    const SensorKind kind = sensorsBegin(rtc.sensorAddr, rtc.sensorChipId);
    if (coldBoot || kind == SensorKind::None) {
        LOG("Érzékelő: %s (cím 0x%02X, chip ID 0x%02X)\n", sensorKindName(kind), rtc.sensorAddr,
            rtc.sensorChipId);
        if (kind == SensorKind::BMP280) LOG("  Figyelem: ez BMP280, páratartalmat nem mér!\n");
    }

    // --- mérés ---
    const Reading r = sensorsMeasure(nowS(), errors);
    if (!rtc.buffer.push(r)) errors |= ERR_BUFFER_OVERFLOW;
    logReading(r);

    // --- kijelző: gombra vagy bekapcsoláskor ---
    const bool showDisplay = buttonWake || coldBoot;
    bool displayOk = false;
    if (showDisplay) {
        displayOk = i2cProbe(cfg::OLED_ADDR) && displayBegin();
        if (displayOk) {
            displayShow(r, rtc, kind, false);
        } else {
            errors |= ERR_NO_DISPLAY;
            LOG("Kijelző nem válaszol a 0x%02X címen\n", cfg::OLED_ADDR);
        }
    }
    const uint32_t displayStart = millis();

    // --- küldés, ha esedékes ---
    const uint32_t now = nowS();
    const bool sendDue = coldBoot || buttonWake || now - rtc.lastSendTs >= rtc.sendIntervalS ||
                         rtc.buffer.size() >= (BUFFER_CAPACITY * 3) / 4;
    bool sent = false;
    if (sendDue) {
        const UplinkResult res = uplinkSend(rtc, errors, kind);
        sent = res.sent;
        if (sent) rtc.lastSendTs = nowS();
        if (displayOk) displayShow(r, rtc, kind, res.wifiOk);
    }
    // Ami most nem ment el, a következő csomagban jelenik meg
    if (!sent) rtc.lastErrors |= errors;

    // --- a kijelző a hátralévő ideig marad ---
    if (displayOk) {
        while (millis() - displayStart < cfg::DISPLAY_ON_MS) delay(50);
        displayOff();
    }

    periphOff();
    scheduleNext(nowS(), coldBoot);
    goToSleep();
}

void loop() {
    // nem fut: minden ciklus a setup()-ban zajlik, utána mélyalvás
}
