# Telepítés Synology NAS-ra (Container Manager)

A szerver egyetlen kis konténer (~5 MB, nincs benne shell), az InternetMonitor Agent mellett fut. Az adatbázis és a napi mentések a `/volume1/docker/weatherstation/data` mappába kerülnek, így a Hyper Backup is menti őket.

## 1. A NAS processzora

DSM > **Vezérlőpult > Információs központ** > Általános > CPU:

- Intel / AMD (Celeron, Atom, Pentium, Ryzen, Xeon) → **amd64**
- Realtek RTD1296 / RTD1619 / RTD1619B, Annapurna Alpine → **arm64**

## 2. Az image elkészítése a PC-n

Indítsd el a Docker Desktopot, majd a repó gyökerében:

```powershell
.\scripts\docker-image.ps1 -Arch amd64
```

(ARM-os NAS-nál `-Arch arm64`; ez emuláció miatt lassabb.) Az eredmény a `dist\weatherstation-server_<verzió>_docker-<arch>.tar` fájl.

## 3. Az image betöltése

Container Manager > **Image > Hozzáadás > Hozzáadás fájlból** > a `.tar` fájl.

## 4. Az adatmappa

1. File Station: hozd létre a `docker/weatherstation/data` mappát.
2. A konténer a 65532-es (nem root) felhasználóként fut, ezért a mappát egyszer neki kell adni. SSH nélkül, a Feladatütemezővel:
   Vezérlőpult > **Feladatütemező > Létrehozás > Ütemezett feladat > Felhasználó által megadott parancsfájl**, felhasználó: `root`, a Feladatbeállításoknál a parancs:

   ```sh
   chown -R 65532:65532 /volume1/docker/weatherstation/data
   ```

   Mentés után jelöld ki és **Futtatás**; utána a feladat törölhető.

## 5. Token az állomáshoz

Kell egy legalább 16 karakteres, véletlen token, amit a szerver és az állomás is ismer. PowerShellben:

```powershell
-join ((1..32) | ForEach-Object { '{0:x}' -f (Get-Random -Maximum 16) })
```

Ha kihagyod, a szerver indításkor a naplóba ír egy javasolt tokent.

## 6. A projekt

Container Manager > **Projekt > Létrehozás**:

- Projekt neve: `weatherstation`
- Útvonal: `/volume1/docker/weatherstation`
- Forrás: compose.yaml létrehozása, és illeszd be a [compose.yaml](compose.yaml) tartalmát
- Írd át:
  - `WS_DEVICES`: `ws-kert-01:<a token>`
  - `WS_ALTITUDE_M`: az állomás tengerszint feletti magassága (pl. a térképről vagy egy GPS-alkalmazásból)

Indítás után a konténer naplójában ezt kell látnod:

```text
INFO ws_server: ws-server 0.1.0 – adatbázis: /data/weatherstation.db, magasság: 112 m, időzóna: Europe/Budapest
INFO ws_server: állomások: ws-kert-01
INFO ws_server: figyelés: http://0.0.0.0:8090
```

Böngészőben: **http://\<NAS-IP\>:8090**. Amíg az állomás nem küldött adatot, „Még nem érkezett adat" látszik.

## 7. Az állomás beállítása

A firmware `include/secrets.h` fájljában (minta: `secrets.example.h`):

```c
#define WS_WIFI_SSID    "a-wifi-neve"
#define WS_WIFI_PASS    "a-wifi-jelszava"
#define WS_SERVER_URL   "http://192.168.1.10:8090"   // a NAS IP-címe
#define WS_DEVICE_TOKEN "<ugyanaz a token>"
#define WS_DEVICE_ID    "ws-kert-01"                 // ugyanaz, mint a WS_DEVICES-ben
```

A NAS-nak legyen fix IP-címe (DHCP-foglalás a routeren). Feltöltés után a soros konzolon ilyen sorok jelennek meg:

```text
Wi-Fi: 192.168.1.57, csatorna 6, RSSI -61 dBm (1432 ms)
Óra beállítva a szerver szerint (eltérés: 1796380000 s)
HTTP POST http://192.168.1.10:8090/api/v1/ingest -> 200 (1 mérés, 214 bájt, összesen 1610 ms)
```

A konténer naplójában pedig: `ws-kert-01: 1/1 mérés`.

## Frissítés

Új image (2–3. lépés), majd Container Manager > Projekt > weatherstation > **Leállítás**, **Építés**. Az adatok megmaradnak.

## Hibakeresés

| Tünet | Ok |
|---|---|
| A konténer újra és újra leáll, a naplóban `hibás beállítás: WS_DEVICES …` | a token rövidebb 16 karakternél, vagy hiányzik a `:` |
| `adatbázis (/data/weatherstation.db): … permission denied` | a 4. lépés (chown) kimaradt |
| Az állomás `HTTP POST … -> 401` | eltér az azonosító vagy a token a `WS_DEVICES` és a `secrets.h` között |
| Az állomás `HTTP POST … -> -1` | a NAS címe vagy portja rossz, vagy a tűzfal blokkolja a 8090-es portot |
| `elutasított adatküldés` a szerver naplójában | ugyanaz, mint a 401 |

## Biztonság

A 8090-es portot **soha ne továbbítsd az internet felé** a routeren. Otthonon kívülről VPN-nel (Synology VPN Server, Tailscale) érd el.

## API

| Végpont | Leírás |
|---|---|
| `POST /api/v1/ingest` | az állomás adatküldése (Bearer token) |
| `GET /api/v1/current[?device=]` | legfrissebb mérés, napi min/max, nyomástrend, akku |
| `GET /api/v1/history?hours=24[&bucket=s][&from=&to=]` | idősor oszlopos formában (diagramokhoz) |
| `GET /api/v1/devices` | az állomások és állapotuk |
| `GET /api/v1/health` | életjel, verzió |
