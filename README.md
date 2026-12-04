# Időjárás-állomás (DIY)

Napelemes, ESP32 alapú kültéri időjárás-állomás cserélhető modulokkal, 3D nyomtatott házzal, és egy Synology NAS-on futó szolgáltatással, amelynek a felülete böngészőből és asztali alkalmazásból (Tauri) érhető el a helyi hálózaton.

- **Állomás:** ESP32 DevKit, BME280 (hőmérséklet, páratartalom, légnyomás), 0,96" OLED, TP4056 + 2×18650, 5 V / 1 W napelem
- **Bővíthető:** eső, szélsebesség, szélirány, talajhő, fényerő, porszenzor
- **Szerver:** Rust (axum) + SQLite, Docker a Synology-n – az InternetMonitor mintájára
- **Felület:** Svelte 5 + uPlot a böngészőben, Tauri 2 asztali alkalmazás tálcaikonnal

A teljes terv: [docs/RENDSZERTERV.md](docs/RENDSZERTERV.md)
