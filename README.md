# Időjárás-állomás (DIY)

Napelemes, ESP32 alapú kültéri időjárás-állomás cserélhető modulokkal, 3D nyomtatott házzal, és egy Synology NAS-on futó szolgáltatással, amelynek a felülete böngészőből és asztali alkalmazásból (Tauri) érhető el a helyi hálózaton.

- **Állomás:** ESP32 DevKit V1, BME280 (hőmérséklet, páratartalom, légnyomás), 0,96" OLED, TP4056 + 2×18650, 5 V / 1 W napelem
- **Bővíthető:** eső, szélsebesség, szélirány, talajhő, fényerő, porszenzor
- **Szerver:** Rust (axum) + SQLite, Docker a Synology-n – az InternetMonitor mintájára
- **Felület:** böngészőben (F1: beépített oldal, F4: Svelte 5 + uPlot), Tauri 2 asztali alkalmazás tálcaikonnal

A teljes terv: [docs/RENDSZERTERV.md](docs/RENDSZERTERV.md)

## Mappák

| Mappa | Tartalom |
|---|---|
| [firmware/](firmware) | ESP32 firmware (PlatformIO) – bekötés, feltöltés, alvóáram-mérés: [firmware/README.md](firmware/README.md) |
| [server/](server) | Cargo workspace: `ws-core` (számítások), `ws-contracts` (API-típusok), `ws-storage` (SQLite), `ws-server` (API + webes felület) |
| [deploy/synology/](deploy/synology) | Container Manager projekt és telepítési leírás |
| [scripts/](scripts) | Docker-image építése a NAS-hoz |
| [docs/](docs) | rendszerterv |

## Fejlesztés

```powershell
cd server; cargo test --workspace
```

A szerver helyben futtatva (`http://127.0.0.1:8090`):

```powershell
cd server; $env:WS_DEVICES="ws-kert-01:0123456789abcdef0123"; $env:WS_BIND="127.0.0.1:8090"; cargo run -p ws-server
```

## Állapot

| Fázis | Állapot |
|---|---|
| F0 – próbapanel, firmware-váz | firmware kész, hardveres teszt folyamatban |
| F1 – szerver MVP | adatfogadás, SQLite, API, webes oldal, Docker-image |
| F2 – energiaellátás | – |
| F3 – nyák + ház | – |
| F4 – teljes UI, asztali app | – |
| F5 – bővítések | – |
