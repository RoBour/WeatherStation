#include "display.h"

#include <U8g2lib.h>
#include <time.h>

#include "config.h"

namespace {

U8G2_SSD1306_128X64_NONAME_F_HW_I2C u8g2(U8G2_R0, U8X8_PIN_NONE);
bool ready = false;

void drawRight(int y, const char* s) {
    u8g2.drawUTF8(128 - u8g2.getUTF8Width(s), y, s);
}

}  // namespace

bool displayBegin() {
    u8g2.setI2CAddress(cfg::OLED_ADDR << 1);
    ready = u8g2.begin();
    if (ready) {
        u8g2.setBusClock(cfg::I2C_HZ);
        u8g2.enableUTF8Print();
    }
    return ready;
}

void displayShow(const Reading& r, const RtcState& st, SensorKind kind, bool wifiOk) {
    if (!ready) return;
    char buf[32];
    u8g2.clearBuffer();

    // --- sárga sáv (0–15): idő, Wi-Fi, akku ---
    u8g2.setFont(u8g2_font_6x12_tf);
    time_t now = time(nullptr);
    if (st.timeSynced) {
        struct tm tmv;
        localtime_r(&now, &tmv);
        strftime(buf, sizeof buf, "%H:%M", &tmv);
    } else {
        snprintf(buf, sizeof buf, "--:--");
    }
    u8g2.drawUTF8(0, 11, buf);
    u8g2.drawUTF8(38, 11, wifiOk ? "WiFi" : "    ");
    if (!isnan(r.vbat)) {
        snprintf(buf, sizeof buf, "%.2fV", r.vbat);
    } else {
        snprintf(buf, sizeof buf, "USB");
    }
    drawRight(11, buf);

    // --- kék rész (16–63) ---
    if (kind == SensorKind::None || isnan(r.t)) {
        u8g2.setFont(u8g2_font_7x13_tf);
        u8g2.drawUTF8(0, 34, "Nincs szenzor");
        u8g2.setFont(u8g2_font_6x10_tf);
        u8g2.drawUTF8(0, 50, "SDA=21 SCL=22 3V3 GND");
    } else {
        u8g2.setFont(u8g2_font_logisoso22_tr);
        snprintf(buf, sizeof buf, "%.1f", r.t);
        int w = u8g2.getStrWidth(buf);
        int x = (128 - w - 14) / 2;
        u8g2.drawStr(x, 41, buf);
        u8g2.setFont(u8g2_font_7x13_tf);
        u8g2.drawUTF8(x + w + 2, 30, "°C");

        u8g2.setFont(u8g2_font_6x10_tf);
        if (!isnan(r.rh)) {
            snprintf(buf, sizeof buf, "Pára %.0f%%", r.rh);
        } else {
            snprintf(buf, sizeof buf, "%s", sensorKindName(kind));
        }
        u8g2.drawUTF8(0, 53, buf);
        snprintf(buf, sizeof buf, "%.1f hPa", r.p);
        drawRight(53, buf);
    }

    u8g2.setFont(u8g2_font_6x10_tf);
    snprintf(buf, sizeof buf, "#%lu", (unsigned long)st.bootCount);
    u8g2.drawUTF8(0, 63, buf);
    snprintf(buf, sizeof buf, "puffer %u/%u", st.buffer.size(), st.buffer.capacity());
    drawRight(63, buf);

    u8g2.sendBuffer();
    u8g2.setPowerSave(0);
}

void displayOff() {
    if (!ready) return;
    u8g2.setPowerSave(1);
}
