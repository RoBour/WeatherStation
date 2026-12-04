#include "uplink.h"

#include <ArduinoJson.h>
#include <HTTPClient.h>
#include <WiFi.h>
#include <sys/time.h>

#include "config.h"
#include "log.h"

namespace {

void putNum(JsonObject o, const char* key, float v, int decimals) {
    if (isnan(v)) return;  // hiányzó érték: kimarad (a szerver null-nak veszi)
    o[key] = serialized(String(v, decimals));
}

void putErrors(JsonArray a, uint32_t e) {
    if (e & ERR_NO_SENSOR) a.add("no_sensor");
    if (e & ERR_SENSOR_READ) a.add("sensor_read");
    if (e & ERR_NO_DISPLAY) a.add("no_display");
    if (e & ERR_WIFI) a.add("wifi");
    if (e & ERR_HTTP) a.add("http");
    if (e & ERR_BUFFER_OVERFLOW) a.add("buffer_overflow");
}

bool waitConnected(uint32_t deadlineMs) {
    while (WiFi.status() != WL_CONNECTED && millis() < deadlineMs) delay(20);
    return WiFi.status() == WL_CONNECTED;
}

bool wifiConnect(RtcState& st) {
    WiFi.persistent(false);
    WiFi.mode(WIFI_STA);
#ifdef WS_STATIC_IP
    {
        IPAddress ip, gw, mask, dns;
        ip.fromString(WS_STATIC_IP);
        gw.fromString(WS_GATEWAY);
        mask.fromString(WS_SUBNET);
        dns.fromString(WS_DNS);
        WiFi.config(ip, gw, mask, dns);
    }
#endif
    const uint32_t start = millis();
    if (st.wifiCacheValid) {
        // Gyors út: ismert csatorna és hozzáférési pont, nincs keresés
        WiFi.begin(WS_WIFI_SSID, WS_WIFI_PASS, st.wifiChannel, st.wifiBssid, true);
        if (waitConnected(start + cfg::WIFI_CACHED_TIMEOUT_MS)) return true;
        LOG("Wi-Fi: az eltárolt csatorna nem működött, teljes keresés\n");
        WiFi.disconnect();
        st.wifiCacheValid = false;
    }
    WiFi.begin(WS_WIFI_SSID, WS_WIFI_PASS);
    if (!waitConnected(start + cfg::WIFI_TIMEOUT_MS)) return false;

    st.wifiChannel = (uint8_t)WiFi.channel();
    memcpy(st.wifiBssid, WiFi.BSSID(), 6);
    st.wifiCacheValid = true;
    return true;
}

void wifiOff() {
    WiFi.disconnect(true);
    WiFi.mode(WIFI_OFF);
}

uint32_t clampInterval(uint32_t v, uint32_t fallback) {
    if (v < cfg::MIN_INTERVAL_S || v > cfg::MAX_INTERVAL_S) return fallback;
    return v;
}

// A szerver válaszának feldolgozása: { server_time, config: { measure_s, send_s } }
bool applyResponse(RtcState& st, const String& body) {
    JsonDocument doc;
    if (deserializeJson(doc, body)) {
        LOG("Válasz: nem JSON, figyelmen kívül hagyva\n");
        return false;
    }
    bool synced = false;
    uint32_t serverTime = doc["server_time"] | 0u;
    if (serverTime > 1600000000u) {  // 2020 utáni, értelmes idő
        int32_t diff = (int32_t)(serverTime - (uint32_t)time(nullptr));
        if (!st.timeSynced || diff > 2 || diff < -2) {
            struct timeval tv = {(time_t)serverTime, 0};
            settimeofday(&tv, nullptr);
            LOG("Óra beállítva a szerver szerint (eltérés: %ld s)\n", (long)diff);
        }
        st.timeSynced = true;
        synced = true;
    }
    JsonObject c = doc["config"];
    if (!c.isNull()) {
        st.measureIntervalS = clampInterval(c["measure_s"] | st.measureIntervalS, st.measureIntervalS);
        st.sendIntervalS = clampInterval(c["send_s"] | st.sendIntervalS, st.sendIntervalS);
    }
    return synced;
}

}  // namespace

bool uplinkConfigured() {
    return strlen(WS_WIFI_SSID) > 0 && strlen(WS_SERVER_URL) > 0;
}

String uplinkBuildPayload(const RtcState& st, uint32_t now, uint32_t errors, SensorKind kind) {
    JsonDocument doc;
    doc["device"] = WS_DEVICE_ID;
    doc["fw"] = WS_FW_VERSION;
    doc["boot"] = st.bootCount;

    JsonArray readings = doc["readings"].to<JsonArray>();
    for (uint16_t i = 0; i < st.buffer.size(); ++i) {
        const Reading& r = st.buffer.at(i);
        JsonObject o = readings.add<JsonObject>();
        o["age_s"] = now >= r.ts ? now - r.ts : 0;
        putNum(o, "t", r.t, 2);
        putNum(o, "rh", r.rh, 1);
        putNum(o, "p", r.p, 2);
        putNum(o, "vbat", r.vbat, 3);
        putNum(o, "vsol", r.vsol, 2);
    }

    JsonObject s = doc["status"].to<JsonObject>();
    s["rssi"] = st.lastRssi;
    s["wake_ms"] = st.lastWakeMs;
    s["sensor"] = sensorKindName(kind);
    s["dropped"] = st.buffer.dropped;
    putErrors(s["errors"].to<JsonArray>(), errors | st.lastErrors);

    String out;
    serializeJson(doc, out);
    return out;
}

UplinkResult uplinkSend(RtcState& st, uint32_t errors, SensorKind kind) {
    UplinkResult res;
    const uint16_t n = st.buffer.size();

    if (!uplinkConfigured()) {
        // Próbaüzem: nincs Wi-Fi, a csomag a konzolra kerül
        String payload = uplinkBuildPayload(st, (uint32_t)time(nullptr), errors, kind);
        LOG("Próbaüzem (nincs secrets.h / szerver) – ezt küldené (%u mérés, %u bájt):\n%s\n",
            n, payload.length(), payload.c_str());
        st.buffer.dropFront(n);
        st.lastErrors = 0;
        res.sent = true;
        return res;
    }

    const uint32_t t0 = millis();
    if (!wifiConnect(st)) {
        LOG("Wi-Fi: nem sikerült csatlakozni (%lu ms)\n", (unsigned long)(millis() - t0));
        wifiOff();
        st.lastErrors |= ERR_WIFI;
        return res;
    }
    res.wifiOk = true;
    st.lastRssi = (int8_t)WiFi.RSSI();
    LOG("Wi-Fi: %s, csatorna %u, RSSI %d dBm (%lu ms)\n", WiFi.localIP().toString().c_str(),
        st.wifiChannel, st.lastRssi, (unsigned long)(millis() - t0));

    String payload = uplinkBuildPayload(st, (uint32_t)time(nullptr), errors, kind);

    HTTPClient http;
    http.setTimeout(cfg::HTTP_TIMEOUT_MS);
    http.setConnectTimeout(cfg::HTTP_TIMEOUT_MS);
    String url = String(WS_SERVER_URL) + "/api/v1/ingest";
    if (http.begin(url)) {
        http.addHeader("Content-Type", "application/json");
        if (strlen(WS_DEVICE_TOKEN) > 0) http.addHeader("Authorization", String("Bearer ") + WS_DEVICE_TOKEN);
        res.httpCode = http.POST(payload);
        if (res.httpCode >= 200 && res.httpCode < 300) {
            res.sent = true;
            st.buffer.dropFront(n);
            st.lastErrors = 0;
            res.timeSynced = applyResponse(st, http.getString());
        } else {
            st.lastErrors |= ERR_HTTP;
        }
        http.end();
    } else {
        st.lastErrors |= ERR_HTTP;
    }
    LOG("HTTP POST %s -> %d (%u mérés, %u bájt, összesen %lu ms)\n", url.c_str(), res.httpCode, n,
        payload.length(), (unsigned long)(millis() - t0));

    wifiOff();
    return res;
}
