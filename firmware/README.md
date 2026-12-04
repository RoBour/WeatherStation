# Firmware – ESP32 (F0: próbapanel)

PlatformIO + Arduino-ESP32 (espressif32 platform 6.x, Arduino core 2.0.x).
A felépítés és a működés: [docs/RENDSZERTERV.md](../docs/RENDSZERTERV.md), 4. fejezet.

## Az F0 célja

1. Az ESP32, a BME280 és az OLED együtt működik, a mérés a soros konzolon olvasható.
2. Kiderül, hogy a szenzor valóban **BME280** (és nem páratartalom nélküli BMP280).
3. A mélyalvás, a gombos ébresztés és az RTC-puffer működik.
4. **Megmérjük a lap alvóáramát** – ettől függ, hogy a napelemes ellátás működhet-e.

## Bekötés a próbapanelen

A tüskesort az OLED-re be kell forrasztani. A lábak sorrendjét **a modulon lévő felirat** szerint kövesd.

| Modul | Láb | ESP32 DevKit V1 |
|---|---|---|
| BME280 | VIN | 3V3 |
| | GND | GND |
| | SCL | D22 |
| | SDA | D21 |
| OLED | VCC (VDD) | 3V3 |
| | GND | GND |
| | SCL (SCK) | D22 |
| | SDA | D21 |
| Nyomógomb | egyik láb | D33 |
| | másik láb | GND |

- A két I2C eszköz ugyanarra a két lábra (D21, D22) kerül, párhuzamosan.
- A gombhoz nem kell ellenállás: a firmware a belső felhúzást használja.
- A D35 (akku) és D34 (napelem) ADC-bemenet az F0-ban bekötetlen; a kijelzőn ilyenkor „USB" látszik. Ha a bekötetlen láb zajt mér, ez nem hiba.

## Fordítás és feltöltés

VS Code + PlatformIO bővítménnyel: nyisd meg a `firmware` mappát, alul válaszd az `env:esp32dev` környezetet, majd Upload és Monitor.

Parancssorból (a `firmware` mappában):

```powershell
~\.platformio\penv\Scripts\pio.exe run -e esp32dev -t upload
```

```powershell
~\.platformio\penv\Scripts\pio.exe device monitor
```

Ha a feltöltés nem indul el, tartsd nyomva a lapon a **BOOT** gombot, amíg a „Connecting..." felirat után a feltöltés megkezdődik.

### Környezetek

| Környezet | Mire való |
|---|---|
| `esp32dev` | F0 próbapanel: soros napló, mérés 1 percenként, küldés 3 percenként |
| `sleeptest` | indulás után azonnal mélyalvás 1 órára – csak az alvóáram méréséhez |
| `station` | kültéri állomás a saját nyákkal (F3-tól): napló nélkül, 5 / 10 perc |

### Wi-Fi és szerver (F1-től)

Másold le az `include/secrets.example.h` fájlt `include/secrets.h` néven, és töltsd ki. Amíg nincs kitöltve, a firmware **próbaüzemben** fut: nem kapcsolja be a Wi-Fi-t, hanem a szervernek szánt JSON-csomagot a soros konzolra írja. Az F0-hoz ez így pont megfelelő.

A szerver telepítése és a token beállítása: [deploy/synology/README.md](../deploy/synology/README.md). Sikeres küldés után a szerver válaszából az állomás beállítja az óráját (a kijelzőn megjelenik az idő), és átveszi a szerveren megadott intervallumokat.

## Mit kell látnod a soros konzolon

```text
=== Időjárás-állomás, firmware 0.1.0 ===
Mérés: 60 s, küldés: 180 s, PERIPH_EN: nem, próbaüzem (nincs szerver)
[#1 bekapcsolás/reset] idő=0
I2C szkenner: 0x3C 0x76  (2 eszköz)
Érzékelő: BME280 (cím 0x76, chip ID 0x60)
  T=22.41 °C  RH=41.3 %  P=1008.62 hPa  VBAT=--  VSOL=--
Próbaüzem (nincs secrets.h / szerver) – ezt küldené (1 mérés, 168 bájt):
{"device":"ws-kert-01","fw":"0.1.0","boot":1,"readings":[{"age_s":0,"t":22.41,...}],...}
Ébren: 30412 ms. Alvás 29.6 s-ig.

[#2 időzítő] idő=60
  T=22.38 °C  RH=41.5 %  P=1008.60 hPa  VBAT=--  VSOL=--
Ébren: 38 ms. Alvás 60.0 s-ig.
```

- Bekapcsoláskor és gombnyomásra az OLED 30 másodpercig mutatja az értékeket, utána kikapcsol.
- Időzítős ébredéskor a lap csak néhány tized másodpercig van ébren (a soros napló miatt valamivel tovább).
- Óra még nincs (`--:--` a kijelzőn): a pontos időt az F1-ben a szerver adja.
- Mélyalvás közben az USB-s soros kapcsolat megszakadhat; a monitor ébredéskor folytatja.

### Hibakeresés

| Tünet | Ok |
|---|---|
| `I2C szkenner: nincs eszköz` | SDA/SCL felcserélve, vagy hiányzik a GND / 3V3 |
| Csak `0x3C` látszik | a BME280 nincs bekötve, vagy rossz a forrasztás |
| `Érzékelő: BMP280` | a modul valójában BMP280: hőmérséklet és nyomás van, páratartalom nincs |
| `Ismeretlen chip ID` | nem Bosch-szenzor válaszolt a 0x76/0x77 címen |
| `Kijelző nem válaszol` | az OLED VCC/GND sorrendje eltér a felirattól, vagy hiányzik a forrasztás |
| A gomb nem ébreszt | nem a D33-ra került, vagy a másik lába nem GND-n van |

## Az alvóáram mérése

Az USB-ről táplált lapon az alvóáram **nem mérhető** (az USB-soros chip és a stabilizátor ilyenkor aktív). A méréshez:

1. Töltsd fel a `sleeptest` környezetet, majd **húzd ki az USB-t**.
2. A multimétert **mA** méréshatárra állítsd (µA-n a mérőellenállás miatt a lap nem indul el), és kösd sorba a táppal.
3. Mérj a két alábbi bekötéssel, és jegyezd fel az eredményt:

| # | Bekötés | Mit mutat | Várható |
|---|---|---|---|
| A | 18650 cella (+) → multiméter → **VIN** láb, (−) → GND | a „rossz bekötés": a lap saját stabilizátora + táp-LED | 5–15 mA |
| B | ugyanez, a piros táp-LED leforrasztása után | a LED nélküli alapfogyasztás | pár mA |
| C | 3,3 V-os labortáp (vagy F2-ben a HT7833) → multiméter → **3V3** láb | a tervezett bekötés | 0,5–2 mA |

> **A 18650 cellát soha ne kösd közvetlenül a 3V3 lábra!** A feltöltött cella 4,2 V-ja tönkreteszi az ESP32-t (max. 3,6 V).

A C mérés eredménye dönti el, marad-e a DevKit a kültéri állomásban (≤ 2 mA: igen; afölött alacsony fogyasztású lapra érdemes váltani, lásd a rendszerterv 2. fejezetét). Ha nincs labortápod, a C mérés az F2-ben, a HT7833 beszerzése után következik.

Mérés közben az OLED és a BME280 lehet bekötve vagy kihúzva – érdemes mindkettőt lemérni, a különbség a modulok saját fogyasztása.

## Az F0 kész, ha

- [ ] Az I2C szkenner a 0x3C és a 0x76 (vagy 0x77) címet látja
- [ ] Az érzékelő típusa ismert (BME280 / BMP280)
- [ ] Az értékek reálisak (szobahőmérséklet, 30–60 % pára, 990–1030 hPa)
- [ ] Az OLED bekapcsoláskor és gombnyomásra mutatja az értékeket, majd kikapcsol
- [ ] Az ébredések 1 percenként jönnek, a puffer száma nő, 3 percenként „elküldi" a csomagot
- [ ] Az A és B alvóáram feljegyezve (a C, ha van labortáp)

## Forrásfájlok

| Fájl | Tartalom |
|---|---|
| `include/config.h` | lábkiosztás, osztók, időzítések, fordítási kapcsolók |
| `include/state.h` | a mélyalvást túlélő állapot és a gyűrűs mérési puffer |
| `include/secrets.example.h` | Wi-Fi, szerver, eszköz-token minta |
| `src/main.cpp` | egy ébredés teljes folyamata, ütemezés, mélyalvás |
| `src/sensors.cpp` | BME280/BMP280 felismerés és forced mérés, ADC, I2C szkenner |
| `src/display.cpp` | OLED-képernyő (U8g2) |
| `src/uplink.cpp` | Wi-Fi (gyors újracsatlakozás), JSON-csomag, HTTP POST, szerverválasz |

Későbbi fázisokban jön: töltéstiltás (F2), akku-védelmi logika (F2), Wi-Fi beállító portál és OTA (F4), eső- és szélmérés (F5).
