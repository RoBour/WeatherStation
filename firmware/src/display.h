#pragma once
#include "sensors.h"
#include "state.h"

// SSD1306 128×64 (felső 16 sor sárga, a többi kék)
bool displayBegin();

// A fő képernyő kirajzolása; a kijelző bekapcsolva marad
void displayShow(const Reading& r, const RtcState& st, SensorKind kind, bool wifiOk);

// Kijelző kikapcsolása (töltéspumpa ki, néhány µA)
void displayOff();
