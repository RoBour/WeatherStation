#pragma once
#include <Arduino.h>

#include "sensors.h"
#include "state.h"

struct UplinkResult {
    bool sent = false;        // a szerver 2xx-szel nyugtázta (próbaüzemben: kiírtuk)
    bool wifiOk = false;
    bool timeSynced = false;  // a szerveridő alapján átállítottuk az órát
    int httpCode = 0;
};

// Van-e beállított Wi-Fi és szerver (különben próbaüzem: JSON a soros konzolra)
bool uplinkConfigured();

// A docs/RENDSZERTERV.md 4.3 szerinti JSON
String uplinkBuildPayload(const RtcState& st, uint32_t now, uint32_t errors, SensorKind kind);

// A puffer elküldése. Siker esetén a puffer kiürül, és a szerver válasza
// (szerveridő, intervallumok) bekerül az állapotba.
UplinkResult uplinkSend(RtcState& st, uint32_t errors, SensorKind kind);
