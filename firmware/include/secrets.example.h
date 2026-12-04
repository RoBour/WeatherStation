#pragma once
// Másold le include/secrets.h néven, és töltsd ki. A secrets.h nem kerül verziókezelésbe.
// Ha a WS_WIFI_SSID vagy a WS_SERVER_URL üres, a firmware "próbaüzemben" fut:
// nem kapcsolja be a Wi-Fi-t, hanem a küldendő JSON-t a soros konzolra írja.

#define WS_WIFI_SSID ""
#define WS_WIFI_PASS ""

// A NAS címe és portja, perjel nélkül, pl. "http://192.168.1.10:8090" (F1-től)
#define WS_SERVER_URL ""
#define WS_DEVICE_TOKEN ""
#define WS_DEVICE_ID "ws-kert-01"

// Opcionális fix IP – gyorsabb kapcsolódás (nincs DHCP), kevesebb energia.
// #define WS_STATIC_IP  "192.168.1.50"
// #define WS_GATEWAY    "192.168.1.1"
// #define WS_SUBNET     "255.255.255.0"
// #define WS_DNS        "192.168.1.1"
