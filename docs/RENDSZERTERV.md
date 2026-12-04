# Időjárás-állomás – rendszerterv

Állapot: **javaslat / v0.1 terv** · 2026-12-04

Ez a dokumentum az egész rendszert írja le: az elektronikát (nyák), az energiaellátást, a firmware-t, a 3D nyomtatott házat, a Synology NAS-on futó szolgáltatást és a felhasználói felületeket (böngésző + asztali alkalmazás). A szoftveres rész szándékosan az InternetMonitor projekt mintáját követi (Rust + axum + SQLite, Svelte 5 + uPlot, Tauri 2, Docker a Synology-n), hogy a kód, a tudás és a build-folyamat újrahasznosítható legyen.

---

## 1. Összkép

```text
 KINT (oszlopon)                                   BENT (helyi hálózat)
+-------------------------------+                 +--------------------------------------+
|  Sugárzásvédő (BME280)        |                 |  Synology NAS – Docker (Container    |
|        | I2C kábel            |                 |  Manager)                            |
|  +-----v-------------------+  |    Wi-Fi        |  +--------------------------------+  |
|  | Elektronikai doboz      |  |   HTTP POST     |  | ws-server (Rust, axum)         |  |
|  |  ESP32 + alaplap (nyák) +--+---------------->|  |  /api/v1/ingest  (állomás)     |  |
|  |  TP4056 + 2×18650       |  |   JSON, 10 perc |  |  /api/v1/...     (UI, REST+WS) |  |
|  |  OLED (gombra)          |  |   <-- config,   |  |  statikus webes UI (Svelte)    |  |
|  +-----^-------------------+  |      OTA        |  |  SQLite (/data)                |  |
|        | 5 V / 1 W napelem    |                 |  +----------------+---------------+  |
|  Bővítés: eső, szél (GX12)    |                 +-------------------|------------------+
+-------------------------------+                                     | REST + WebSocket
                                                       +--------------+---------------+
                                                       | Böngésző (PC, telefon – PWA) |
                                                       | Asztali app (Tauri 2, tálca) |
                                                       +------------------------------+
```

Fő elvek:

1. **Az állomás „buta" és takarékos**: mér, pufferel, ritkán küld. Minden számítás (harmatpont, tengerszinti nyomás, trend, előrejelzés, statisztika) a szerveren történik.
2. **Minden modul cserélhető**: az ESP32, a töltő, a kijelző és a szenzorok aljzatba / csatlakozóba kerülnek, semmi nincs közvetlenül beforrasztva.
3. **Bővíthető**: tartalék I2C, 1-Wire, UART, eső- és szélcsatlakozó a nyákon; a szerver adatmodellje nem csak a mostani szenzorokra van szabva.
4. **Csak helyi hálózat**: nincs felhő, nincs port-nyitás. Távoli eléréshez Synology VPN vagy Tailscale.

---

## 2. Fontos megállapítások a meglévő alkatrészekről (olvasd el először)

A megállapítások a meglévő alkatrészek fotója alapján készültek (2026-12-04).

| Alkatrész (a fotón) | Megállapítás | Teendő |
|---|---|---|
| **2 db UltraFire „9800 mAh" 18650 cella** | Ilyen 18650 cella fizikailag nem létezik; a legjobb valódi cellák 3500 mAh körüliek. Az **UltraFire** a hamisított, gyenge minőségű cellák legismertebb neve: a valódi kapacitás jellemzően 500–1500 mAh, a belső ellenállás nagy, a cellák gyakran újracsomagoltak, és nem mindig van bennük védelem. Egy napon álló, nyáron 60 °C fölé melegedő dobozban ez **tűzbiztonsági kockázat**. | Asztali próbákhoz (F0–F2) felügyelet mellett használhatók. **A kint hagyott állomásba márkás cellák kellenek** (pl. Samsung 35E, LG MJ1, Molicel P28A, megbízható boltból). A tervezés 2×2000 mAh-val számol. |
| **2 db egycellás 18650-foglalat** | Nyákba forrasztható lábakkal; a két cella **párhuzamosan** kerül bekötésre. | A cellákat összekötés előtt azonos feszültségre kell tölteni (eltérés < 0,05 V), különben nagy kiegyenlítő áram folyik. A foglalatok a doboz aljára kerülnek, vezetékkel a `J_BAT`-ra. |
| **ESP32 DevKit V1, 30 lábas** (DOIT-klón, CP2102/CH340 USB-soros chip, piros táp-LED) | A lapon az AMS1117 stabilizátor, a táp-LED és az USB-soros chip miatt mélyalvásban **5–15 mA** a fogyasztás, ha a VIN lábon kapja a tápot. Ez napelemmel télen nem tartható fenn. A tervben használt összes GPIO kivezetésre került a 30 lábas változaton is (VP=36, VN=39, RX2=16, TX2=17). | Az ESP32 a **3V3 lábon** kap tápot egy saját, kis nyugalmi áramú stabilizátorról (HT7833), a táp-LED-et leforrasztjuk. Így 0,5–2 mA várható (lapkafüggő, mérni kell). Ha ez is kevés, később egy alacsony fogyasztású lapra cseréljük (pl. FireBeetle ESP32-E) egy aljzatba illő adapterrel. A nyák aljzata **2×15 lábas, 25,4 mm-es sortávval**: ezt a te lapodon tolómérővel ellenőrizni kell. |
| **TP4056 modul védelemmel (HW-107: B+/B-, OUT+/OUT-, micro-USB)** | Az OUT+ kimenet a **cellafeszültség (3,0–4,2 V)**, nem 5 V. A modul alapból 1 A töltőáramra van állítva; az R_PROG ezen a változaton valószínűleg az **R3** („122" = 1,2 kΩ jelölés), ellenőrizni kell. A napelem csak ~200 mA-t ad. **A TP4056 nem figyeli a hőmérsékletet**: 0 °C alatt Li-ion cellát tölteni károsító (lítiumkiválás). | R_PROG csere 4,7–5,6 kΩ-ra (≈ 250–210 mA) javasolt. Fagyban töltéstiltás: a nyákon opcionális töltéstiltó kör (3.4. fejezet). Alternatíva: bq24074 alapú napelemes töltőmodul NTC-bemenettel. A micro-USB aljzat a műhelyben jól jön az akku feltöltésére. |
| **BME280 modul, lila, 4 lábas (VIN, GND, SCL, SDA)** | Csak I2C, saját stabilizátorral, 3,3 V-ról is működik. Az olcsó modulok egy része valójában **BMP280** (nincs páratartalom). Dobozban, a saját elektronikája mellett **több fokot téved** (önmelegedés, napsütés). | Az első teszt egy I2C-szkenner és egy chip ID ellenőrzés (BME280 = 0x60, BMP280 = 0x58). A szenzor **külön sugárzásvédőbe** kerül, kábellel. |
| **0,96" OLED (sárga/kék), 4 lábas, a tüskesor még nincs beforrasztva** | A lábsorrend ezen a típuson **GND, VCC, SCL, SDA** – vannak VCC-vel kezdődő változatok is, ezért a beforrasztás előtt a feliratot kell követni. Folyamatos üzemben sokat fogyaszt és beég; kint, hidegben lassul. A felső 16 pixelsor sárga, a többi kék. | A nyákon az OLED-csatlakozó lábsorrendje a lapod feliratához igazodik. A kijelző csak **gombnyomásra** kapcsol be 30 másodpercre. Felső sáv: idő, akku, Wi-Fi; alsó: hőmérséklet nagyban, pára, nyomás + trend. |
| **Napelem 5 V / 1 W, 84×84 mm**, a hátoldal közepén + és − forrasztási ponttal | Kicsi, de elég, ha a fogyasztás rendben van (lásd 3.6). Az epoxis panel UV-tól idővel sárgul. A forrasztási pontok csupaszok. | A vezetékek beforrasztása után a pontokat ragasztóval vagy epoxival kell lezárni (húzásmentesítés + vízzárás). 60°-os dőlésszög dél felé (téli optimum Magyarországon), opcionálisan átlátszó UV-álló lakk. |

---

## 3. Hardver – áramkör

### 3.1 Blokkvázlat

```text
 Napelem ──J_SOL──►|SS14──[töltéstiltó, opc.]──► TP4056 IN+     B+/B- ◄──J_BAT── 2×18650 (párhuzamos)
                 │                                   OUT+ (3,0–4,2 V)
                 └─ osztó → GPIO34 (VSOL)               │
                                                         ├─ osztó 1M/1M → GPIO35 (VBAT)
                                                    SW_MAIN (főkapcsoló)
                                                         │
                                                      HT7833 (3,3 V, 500 mA, Iq ≈ 4 µA)
                                                         │  + 470 µF low-ESR + 10 µF + 100 nF
                                                       3V3 ──JP1──► ESP32 3V3 láb
                                                         │
                                         GPIO32 ──► AO3401 (P-FET) ──► 3V3_SW (kapcsolt periféria-táp)
                                                                          ├─ OLED, BME280, bővítő I2C
                                                                          ├─ 1-Wire, szél, NTC
```

### 3.2 Lábkiosztás (ESP32 DevKit V1, 30 lábas)

A rögzítő („strapping") lábakat (GPIO0, 2, 5, 12, 15) és az ADC2-t (Wi-Fi alatt nem használható) kerüljük. Az ébresztésre használt lábak RTC-képesek.

| GPIO | Funkció | Megjegyzés |
|---|---|---|
| 21 / 22 | I2C SDA / SCL | OLED (0x3C), BME280 (0x76/0x77), bővítő I2C, AS5600 szélirány |
| 32 | `PERIPH_EN` | P-FET kapu, aktív alacsony; 100 k felhúzás → alvásban a perifériák biztosan ki vannak kapcsolva |
| 33 | Gomb (`ext0` ébresztés) | aktív alacsony, 100 k felhúzás, 100 nF pergésmentesítés; hosszú nyomás = Wi-Fi beállító portál |
| 35 | `VBAT_ADC` | 1 M / 1 M osztó + 100 nF (ADC1_CH7) |
| 34 | `VSOL_ADC` | 1 M / 470 k osztó + 100 nF (ADC1_CH6) – mutatja, van-e napfény / töltés |
| 39 | `TBOX_ADC` | 10 k NTC + 10 k osztó a kapcsolt tápról – doboz/akku hőmérséklet a töltéstiltáshoz |
| 36 | `WIND_DIR_ADC` | ellenállás-hálózatos szélzászlóhoz (ha nem AS5600-at használunk) |
| 27 | Esőmérő (`ext1`, ANY_HIGH) | reed-kapcsoló 3V3 felé, 1 M lehúzás, 100 nF |
| 26 | Szélsebesség impulzus | RTC láb → ULP társprocesszor számlálja alvás közben |
| 25 | `CHG_INHIBIT` | töltéstiltó kör vezérlése, alvás alatt `rtc_gpio_hold` tartja |
| 4 | 1-Wire | 4,7 k felhúzás – pl. DS18B20 talajhőmérő |
| 16 / 17 | UART2 RX / TX | pl. PMS5003 porszenzor (5 V-os, külön tápot igényel) |
| 13, 14 | tartalék GPIO | kivezetve |

### 3.3 A nyák (alaplap) kialakítása

- **KiCad**, 2 rétegű, kb. **100 × 75 mm** (JLCPCB-n 100×100 alatt ugyanannyiba kerül), 1,6 mm, HASL, 4 db M3 rögzítőfurat.
- **Minden modul női tüskesorba kerül** (2,54 mm):
  - ESP32: 2 × 15 lábas aljzat (30 lábas DevKit V1). **Vigyázat:** a klón lapok sortávolsága eltér (22,86 mm vagy 25,4 mm; a 30 lábas DOIT-lapnál jellemzően 25,4 mm). A te lapodat tolómérővel lemérjük; a nyákra mindkét sortávolság furatai felkerülhetnek, így egy későbbi csere-lap is belefér.
  - TP4056: 2 × 2 + 2 lábú aljzat a modul pad-jeihez forrasztott tüskékkel (vagy a modul helyére csavaros sorkapocs).
  - OLED: 4 lábas aljzat **és** egy párhuzamos JST-XH csatlakozó, ha a kijelző a fedélbe kerül kábellel.
- **Külső csatlakozók** – mind a nyák egyik élén, hogy a kábelek a doboz alján jöjjenek ki:
  - `J_SOL` napelem: 2 pólusú csavaros sorkapocs (5,08 mm)
  - `J_BAT` akku: JST-XH 2 pólus + párhuzamos csavaros sorkapocs
  - `J_I2C1` (BME280), `J_I2C2` (bővítő): JST-XH 4 pólus (3V3_SW, GND, SDA, SCL) + egy Qwiic/STEMMA QT (JST-SH) aljzat
  - `J_RAIN`: JST-XH 2 pólus · `J_WIND`: JST-XH 4 pólus (3V3_SW, GND, SPEED, DIR) + opcionális RJ11 (6P4C) hely – ez kompatibilis a kész Misol/SparkFun szélmérő-készletekkel
  - `J_1W`: 3 pólus · `J_UART`: 4 pólus · `J_GPIO`: 4 pólus (13, 14, 3V3, GND)
  - `J_BTN`: 2 pólus a doboz falába szerelt IP67 nyomógombhoz
- **Kapcsolók / jumperek**: `SW_MAIN` főkapcsoló; `JP1` – a saját 3,3 V-ot leválasztja az ESP32-ről **USB-s programozás idejére** (különben két stabilizátor hajt egymásba); `JP2` – a töltéstiltó kör áthidalása, ha nincs beültetve.
- **Alkatrészek**: furatszerelt, ahol lehet; az SMD-k nagy tokozásúak (SOT-23, SOT-89, 1206), kézzel forraszthatók, vagy a JLCPCB beülteti.
- Tesztpontok: VBAT, 3V3, 3V3_SW, VSOL, GND – az áramfelvétel méréséhez a `SW_MAIN` helyén egy 2 lábú „ampermérő-jumper" is van.

Elrendezés-vázlat:

```text
+--------------------------------------------------------------------+
| (o)  [J_SOL] [J_BAT]  SS14  [ TP4056 aljzat ]  HT7833  C470  [SW][JP1] (o)
|                        CHG-tiltó (Q1-Q3, JP2)                       |
|      +-------------------------------------------------------+      |
|      |          ESP32 DevKit – 2×15 aljzat (2 sortáv)         |      |
|      +-------------------------------------------------------+      |
|  NTC   PERIPH_EN FET   osztók                    [OLED 4p] [OLED JST]
| (o) [I2C1][I2C2][Qwiic][1W][RAIN][WIND][RJ11][UART][GPIO][BTN]  (o) |
+--------------------------------------------------------------------+
       ^ minden külső csatlakozó a nyák alsó élén ^
```

### 3.4 Töltéstiltó kör fagy esetére (opcionális, beültethető)

A napelem és a TP4056 közé egy felső oldali P-FET (AO3401) kerül. Alapállapotban (ha az ESP32 nem működik, vagy lemerült az akku) a kapu le van húzva, tehát **a töltés engedélyezett** – így a rendszer mindig magához tud térni. Ha az ESP32 a doboz-NTC alapján **+1 °C alatti** hőmérsékletet mér, a `GPIO25` egy 2N7002 + egy második P-FET segítségével a kaput a forrásra húzza, és a töltés leáll; +3 °C fölött újra engedélyez (hiszterézis). A láb állapotát alvás alatt az `rtc_gpio_hold_en()` tartja. Ha nem ültetjük be, a `JP2` áthidalja.

Egyszerűbb alternatíva: a TP4056 helyére **bq24074 napelemes töltőmodul** (pl. Adafruit 4755), ami 10 k NTC-vel hardveresen tiltja a fagyban töltést. A nyákon a töltőmodul helye ezért csatlakozókkal leválasztható.

### 3.5 Bővítések

| Bővítés | Javasolt megoldás | Bekötés |
|---|---|---|
| **Csapadék** | Billenőedényes esőmérő, 3D nyomtatva (tölcsér Ø 110–120 mm, rács a levelek ellen), mágnes + reed-kapcsoló, kb. 0,2–0,3 mm / billenés (kalibrálni kell) | `J_RAIN`, minden billenés felébreszti az ESP32-t (~30 ms), RTC-számláló |
| **Szélsebesség** | 3 kanalas anemométer (Ø 50 mm kanalak, 608-as csapágy), mágnes + reed vagy DRV5032 Hall-szenzor | `J_WIND` SPEED → GPIO26, a **ULP társprocesszor** számol alvás közben → valódi átlag és széllökés |
| **Szélirány** | AS5600 mágneses szögérzékelő + diametrális mágnes (pontos, I2C), vagy 8 reed + ellenállás-hálózat (ADC) | I2C2 vagy `WIND_DIR_ADC` |
| **Kész készlet** | Misol / SparkFun Weather Meter Kit (eső + szél + irány RJ11-gyel) | RJ11 hely a nyákon |
| Talajhő | DS18B20 vízálló szonda | `J_1W` |
| Fényerő / UV | VEML7700, LTR390 | Qwiic |
| Porszenzor | PMS5003 (5 V, 80 mA!) – csak ritka mintavétellel, külön step-up taggal | `J_UART` |

Kültéri csatlakozónak a dobozon **GX12 (aviation) 4 pólusú** csatlakozókat javaslok: olcsók, csavarosak, vízállók, és egy szenzor szerszám nélkül le-/felcsatlakoztatható.

### 3.6 Energiamérleg

Feltételezés: mérés 5 percenként, adatküldés 10 percenként (pufferelve), Wi-Fi fix IP-vel és eltárolt csatornával/BSSID-vel (~1,2 s kapcsolat + küldés, átlag ~110 mA).

| Tétel | Optimalizált DevKit (3V3 lábon, LED nélkül) | Rossz bekötés (VIN-ről, LED-del) |
|---|---|---|
| Mélyalvás | ~1 mA × 24 h ≈ **24 mAh** | ~10 mA × 24 h ≈ 240 mAh |
| Mérési ébredés (288 × ~40 ms × 40 mA) | ≈ 0,1 mAh | ≈ 0,1 mAh |
| Küldés (144 × 1,2 s × 110 mA) | ≈ **5,3 mAh** | ≈ 5,3 mAh |
| Osztók, töltő, LDO | ≈ 0,2 mAh | – |
| **Összesen / nap** | **≈ 30 mAh** | **≈ 245 mAh** |

- **Akku**: 2 × 2000 mAh párhuzamosan, 80 % kihasználva ≈ 3200 mAh → napfény nélkül kb. **100 nap** (optimalizáltan), illetve **13 nap** rossz bekötéssel.
- **Napelem decemberben** (Magyarország, ~1 kWh/m²/nap vízszintes, 60°-os déli dőléssel ~1,5 kWh/m²/nap): 1 W × 1,5 h × ~0,6 (lineáris töltő, szennyeződés, hó) ≈ 0,9 Wh ≈ **~240 mAh/nap átlagosan**; borult napokon ennek töredéke.
- **Következtetés**: optimalizált bekötéssel a rendszer egész évben önellátó, nagy tartalékkal. A rossz bekötés télen lemerül – ezért kulcsfontosságú a 3V3 lábas táplálás és az alvóáram **mérése** az első prototípuson.
- **Akku-védelem a firmware-ben**: VBAT < 3,50 V → csak 30 percenként küld, OLED tiltva; < 3,35 V → 1 órás alvás Wi-Fi nélkül; a TP4056 modul védelme 2,5 V-on old le.

---

## 4. Firmware (ESP32)

**Eszközök**: PlatformIO + Arduino-ESP32 2.0.x (espressif32 platform 6.x). Könyvtárak: `U8g2` (OLED, energiatakarékos mód), `Adafruit BME280` / `BMP280` (forced mode), `ArduinoJson`, `HTTPClient`, `Preferences`, `WiFiManager` (beállító portál). A ULP-s impulzusszámláláshoz később ESP-IDF komponens (`arduino + espidf` keretrendszer).

### 4.1 Egy ébredés folyamata

```text
ÉBREDÉS (időzítő | gomb | esőbillenés)
  ├─ esőbillenés? → RTC-számláló++ → azonnal vissza alvásba (~30 ms)
  ├─ PERIPH_EN be → BME280 forced mérés, ADC-k (VBAT, VSOL, TBOX), ULP szélszámláló kiolvasása
  ├─ mérés → RTC memóriában lévő gyűrűs pufferbe (max. 48 rekord ≈ 4 óra)
  ├─ töltéstiltás döntés (TBOX hiszterézissel) → GPIO25 + hold
  ├─ küldés esedékes? (10 perc | puffer ¾-ig tele | gomb | nagy változás)
  │     └─ Wi-Fi (fix IP, eltárolt csatorna+BSSID) → POST /api/v1/ingest
  │          └─ válasz: szerveridő, új konfig, OTA-verzió → ha kell: OTA frissítés
  ├─ gomb? → OLED 30 s, utána kikapcsol
  └─ I2C lábak nagyimpedanciára, PERIPH_EN ki → mélyalvás (időzítő + ext0 + ext1)
```

### 4.2 Részletek

- **Időbélyeg NTP nélkül**: minden rekord `age_s` mezőt kap (hány másodperce mérte); a szerver a beérkezéskor számolja ki az abszolút időt. Így a pontatlan RTC és a kihagyott küldések sem okoznak gondot.
- **Hibatűrés**: ha a szerver nem érhető el, a puffer megmarad és a következő küldéskor minden rekord felmegy; tele puffernél a legrégebbi rekordok összevonódnak. Wi-Fi-kísérlet max. 8 s, utána feladja (energia!).
- **Konfiguráció a szerverről**: mérési/küldési intervallum, magasság, kalibrációs eltolások (hőmérséklet, pára) – a válaszban érkezik, a `Preferences` (NVS) tárolja. Nem kell újraflashelni.
- **OTA**: a szerver megmondja a legújabb firmware verziót; az állomás csak akkor tölti le, ha VBAT > 3,7 V.
- **Wi-Fi beállítás**: a gomb 5 s-os nyomására `WiFiManager` hozzáférési pont + weboldal (SSID, jelszó, szerver címe, eszköz-token).
- **Esőmérő-csapda**: ha a reed-kapcsoló a billenőedény nyugalmi helyzetében zárva marad (rossz mágneshelyzet), az `ext1` folyamatosan ébresztene. A firmware ezt észleli és az adott ciklusban letiltja az esőébresztést, hibát jelez a szervernek.
- **Kijelző-elrendezés** (128×64, felső 16 sor sárga):

```text
+--------------------------------+
| 14:32   ▲ 1016 hPa   ▮▮▮▯ ▂▄▆ |  <- sárga: idő, trend, akku, Wi-Fi
|--------------------------------|
|        -3.4 °C                 |  <- kék: nagy betűs hőmérséklet
|  Pára 82 %     Harmatp. -6.1   |
|  Ma: -5.2 / 1.8   Eső 0.0 mm   |
+--------------------------------+
```

### 4.3 Adatcsomag (állomás → szerver)

```json
POST /api/v1/ingest
Authorization: Bearer <eszköz-token>

{
  "device": "ws-kert-01",
  "fw": "0.3.1",
  "boot": 1832,
  "readings": [
    { "age_s": 540, "t": -3.41, "rh": 82.1, "p": 1003.82, "vbat": 3.92, "vsol": 0.12, "tbox": -1.2,
      "rain_tips": 0, "wind_avg": null, "wind_gust": null, "wind_dir": null },
    { "age_s": 240, "t": -3.38, "rh": 82.4, "p": 1003.79, "vbat": 3.92, "vsol": 0.10, "tbox": -1.3 }
  ],
  "status": { "rssi": -71, "wake_ms": 1180, "charging_inhibited": true, "errors": [] }
}
```

Válasz:

```json
{ "server_time": 1764855120, "config": { "measure_s": 300, "send_s": 600, "altitude_m": 112 },
  "ota": { "version": "0.3.2", "url": "/firmware/ws-0.3.2.bin", "sha256": "..." } }
```

---

## 5. 3D nyomtatott ház

**Tervezőeszköz**: **OpenSCAD**, paraméteresen (a méretek – nyák, akkutartó, csavarok, tömítés – változókban), így a modell a valódi alkatrészekhez igazítható és verziókezelhető. Az STL-ek a `hardware/enclosure/stl/` mappába kerülnek.

**Anyag**: **ASA** (legjobb UV- és hőállóság) vagy **PETG**, **fehér** színben. **PLA-t ne használj** – nyári napsütésben a doboz 60 °C fölé melegszik, és a PLA deformálódik. Tömítéshez TPU.

### 5.1 Részegységek

1. **Elektronikai doboz** (belső méret kb. 120 × 95 × 60 mm)
   - Nyák 4 db M3 távtartón, akkutartó (2×18650) a doboz aljára csavarozva, kábelkötegelő-fülek.
   - Fedél körbefutó horonyban TPU-tömítéssel (vagy 2 mm-es szilikonzsinórral), **M3 beültethető menetes betétek** (heat-set insert) – sokszor nyitható, nem kopik ki a menet.
   - **Minden kábel alulról lép be** (PG7 tömszelence vagy GX12 csatlakozó), csepegőhurokkal.
   - Páramentesítés: alul egy labirintusos szellőző vagy M12-es Gore-membrán + szilikagél tasak a dobozban (a hőingadozás miatt egyébként bepárásodik).
   - OLED-ablak: 2 mm-es akrillap beragasztva; mellette IP67-es 12 mm-es nyomógomb.
2. **Napelem-tartó**: külön, dönthető konzol a doboz tetején (30°–75° között állítható, javasolt **60° dél felé**), a panel süllyesztett keretben, peremmel az esővíz elvezetésére. A kábel tömszelencén át lép a dobozba.
3. **Sugárzásvédő (Stevenson-ernyő)**: 8 db egymásra rakható, kettős zsalus tányér (Ø 110 mm, 12 mm távolság), M4-es menetes szárakon, fehér ASA-ból; belül tartó a BME280-nak. A doboztól **legalább 15 cm-re**, oldalt egy karon – így a doboz és a napelem melege nem torzítja a mérést. A BME280 lapkát a szenzorfurat kivételével védőlakkal vonjuk be.
4. **Rögzítés**: oszlopbilincs Ø 25–42 mm-es csőhöz (M5 csavarokkal vagy U-csavarral), plusz egy keresztkar a későbbi szélmérőknek. Javasolt magasság: a sugárzásvédő 1,5–2 m-en, fal / tető / aszfalt hőjétől távol.
5. **Bővítő modulok** (később): billenőedényes esőmérő (tölcsér + edény + ház), anemométer-kanalak, szélzászló AS5600-tartóval.

```text
          ┌──────────┐  <- napelem 60°-ban (dél)
          │ ░░░░░░░░ │
          └────┬─────┘
       ┌───────┴───────┐
       │ [OLED]  (o)   │  <- elektronikai doboz (gomb, ablak)
       │               │
       └──┬──┬──┬──────┘ ──karon──►  ≡≡≡  sugárzásvédő (BME280)
          GX12  PG7                   ≡≡≡
       ───────── oszlop ─────────     ≡≡≡
```

Nyomtatási javaslat: 0,2 mm rétegvastagság, 4 fal, 30–40 % kitöltés (gyroid), a doboz falai 2,4–3 mm.

---

## 6. Szerver a Synology NAS-on

### 6.1 Technológia – az InternetMonitor mintájára

| Réteg | Választás | Indok |
|---|---|---|
| Szolgáltatás | **Rust, `axum`** – egyetlen statikus bináris | ugyanaz, mint az IM Agent; ~10 MB memória, ARM64 és x86-64 |
| Tárolás | **SQLite** (WAL), a `/data` kötetben | 5 perces adat ~105 ezer sor/év – bőven elég, egy fájl, könnyű menteni |
| Webes UI | **Svelte 5 + TypeScript + Vite + uPlot**, a binárisba ágyazva (`rust-embed`) | ugyanaz a stack és diagramkönyvtár, mint az IM-ben |
| Asztali UI | **Tauri 2** – ugyanazt a Svelte UI-t tölti be, tálcaikonnal | az IM shell-jének újrahasznosítása |
| Telepítés | **Docker**, Container Manager „projekt" `compose.yaml`-lal | az IM `packaging/docker` mintája |
| Típusok | `ts-rs` a DTO-kból → TypeScript | az IM `im-contracts` mintája |

Cargo workspace:

| Crate | Feladat |
|---|---|
| `ws-core` | Számítások I/O nélkül: harmatpont, hőérzet, tengerszinti nyomás, 3 órás nyomástrend, egyszerű Zambretti-előrejelzés (magyar szöveggel), Beaufort, csapadékösszegzés. Teljesen unit-tesztelhető. |
| `ws-storage` | SQLite, migrációk, óránkénti/napi aggregálás, megőrzés. |
| `ws-contracts` | API DTO-k + generált TypeScript típusok. |
| `ws-server` | `axum` API, WebSocket élő adat, riasztások, OTA-fájlok kiszolgálása, beágyazott UI. |

### 6.2 Adatmodell (első változat)

- `devices` – id, név, token-hash, magasság, kalibrációk, firmware-verzió, utolsó jelentkezés.
- `readings` – `ts`, `device_id`, `temp_c`, `rh_pct`, `pressure_hpa`, `vbat`, `vsol`, `tbox_c`, `rain_tips`, `wind_avg_ms`, `wind_gust_ms`, `wind_dir_deg`, `extra` (JSON a jövőbeli szenzoroknak). Minden mérő mező opcionális, így új szenzor bekötésekor nem kell sémát módosítani az első lépésben.
- `readings_hourly`, `readings_daily` – min/max/átlag, csapadékösszeg; ebből jönnek a hosszú távú diagramok.
- `device_status` – RSSI, ébrenléti idő, hibák, töltéstiltás állapota (az állomás „egészsége").
- `alerts` – riasztási események (kezdet, vég, típus).
- `settings` – kulcs-érték.

A nyers adatot nem töröljük (évente néhány MB), az aggregátumok csak a gyors lekérdezést szolgálják.

### 6.3 API

| Végpont | Leírás |
|---|---|
| `POST /api/v1/ingest` | állomás adatküldés (eszköz-token) → válaszban konfig + OTA |
| `GET /api/v1/current` | legfrissebb értékek + számított mezők + trend + előrejelzés |
| `GET /api/v1/history?from&to&res=raw\|1h\|1d&fields=` | idősorok a diagramokhoz |
| `GET /api/v1/stats?period=day\|month\|year` | min/max/átlag, rekordok, csapadékösszegek |
| `GET /api/v1/devices`, `PUT /api/v1/devices/{id}` | állomások, konfiguráció, kalibráció (admin token) |
| `GET /api/v1/alerts` | riasztások |
| `GET /api/v1/export.csv` | CSV export |
| `WS /api/v1/live` | élő frissítés minden beérkezett adatnál |
| `GET /firmware/...` | OTA binárisok |

Hozzáférés: a helyi hálózatról az olvasás token nélkül megy (vagy opcionális PIN), a módosító végpontokhoz admin token kell; az állomások saját tokennel küldenek.

### 6.4 Telepítés Synology-ra

A kész fájl: [deploy/synology/compose.yaml](../deploy/synology/compose.yaml), a lépésről lépésre leírás: [deploy/synology/README.md](../deploy/synology/README.md). A beállítások környezeti változók (`WS_DEVICES` = állomás:token párok, `WS_ALTITUDE_M`, `WS_TZ`, opcionálisan `WS_MEASURE_S` / `WS_SEND_S`, `WS_BACKUP_DAYS`), így a Container Manager felületén szerkeszthetők; a konténerben nincs shell.

- A NAS-on már fut a **Container Manager** és benne az InternetMonitor Agent; az időjárás-szerver egy második projekt lesz mellette, ugyanazzal a módszerrel (Projekt > Létrehozás, `compose.yaml` beillesztése).
- **Nincs portütközés**: az IM Agent `network_mode: host`-tal a 8765-ös porton fut, az időjárás-szerver bridge hálózaton a **8090**-es portot publikálja. Az állomásnak és a böngészőnek csak ezt az egy portot kell elérnie.
- A konténer az IM-hez hasonlóan nem root felhasználóként fut (UID 65532). Az adatmappát egyszer neki kell adni (`chown 65532:65532`), SSH nélkül a DSM Feladatütemezőjével.
- Az image-et ugyanazzal a build-folyamattal készítjük, mint az IM Agentét (statikus bináris, minimális alap image), és a NAS-ra `.tar`-ként töltjük fel (`scripts/docker-image.ps1`, majd Container Manager > Image > Hozzáadás fájlból).
- Az image **multi-arch** (linux/amd64 + linux/arm64), a NAS processzorától függetlenül működik.
- A NAS kapjon **fix IP-t** (DHCP-foglalás a routeren) – ezt írjuk be az állomásba.
- Mentés: Hyper Backup a `/volume1/docker/weatherstation` mappára; plusz a szerver naponta `VACUUM INTO`-val pillanatképet készít.

---

## 7. Felhasználói felületek

### 7.1 Webes felület (`http://<nas-ip>:8090`)

- **Áttekintés**: nagy hőmérséklet-kártya (mai min/max, hőérzet), páratartalom + harmatpont, légnyomás + trendnyíl + szöveges előrejelzés („Javuló idő", „Csapadék várható"), csapadék (1 óra / ma / 24 óra), szél (ha van); „utoljára jelentkezett: 3 perce".
- **Diagramok** (uPlot): 24 óra / 7 nap / 30 nap / 1 év / egyéni időszak; több adatsor egymás alatt, szinkronizált kurzorral.
- **Statisztika**: napi/havi táblázat, rekordok (leghidegebb éjszaka, legnagyobb napi eső), fagyos napok száma.
- **Állomás állapota**: akkufeszültség- és töltési görbe, napelem-feszültség, Wi-Fi jelerősség, ébrenléti idő, firmware-verzió, hibák.
- **Beállítások**: intervallumok, magasság, kalibráció, riasztási küszöbök, OTA-feltöltés.
- **PWA**: telefonon „hozzáadás a kezdőképernyőhöz", sötét/világos téma.

### 7.2 Asztali alkalmazás (Tauri 2)

- Ugyanaz a Svelte UI, de a NAS címét egyszer kell megadni (vagy mDNS-sel megtalálja).
- **Tálcaikon a pillanatnyi hőmérséklettel** (az ikon dinamikusan rajzolva, pl. „-3°"), színkóddal; tooltipben pára, nyomás, trend.
- Natív értesítések: fagy (< 0 °C), gyors nyomásesés (> 3 hPa / 3 óra → viharveszély), állomás nem jelentkezik (> 30 perc), alacsony akkufeszültség.
- Kis „widget" ablak (az IM Gaming Monitor ablakának mintájára), mindig felül.

---

## 8. Mappaszerkezet

```text
WeatherStation/
├─ README.md
├─ docs/                     RENDSZERTERV.md, később DECISIONS.md, API_CONTRACT.md, ...
├─ firmware/                 PlatformIO projekt (ESP32)
├─ hardware/
│  ├─ pcb/                   KiCad projekt, gyártási fájlok (Gerber, BOM)
│  └─ enclosure/             OpenSCAD forrás + stl/
├─ server/                   Cargo workspace (ws-core, ws-storage, ws-contracts, ws-server)
├─ apps/
│  ├─ ui/                    Svelte 5 webes felület (a szerverbe ágyazva)
│  └─ desktop/               Tauri 2 shell
└─ deploy/synology/          compose.yaml, telepítési leírás
```

---

## 9. Ütemterv

| Fázis | Tartalom | Kész, ha |
|---|---|---|
| **F0 – próbapanel** | ESP32 + BME280 + OLED dugaszolós panelen, USB-ről; firmware-váz, mélyalvás; **alvóáram mérése a 3V3 lábon** | az alvóáram ≤ 2 mA, a mérés soros porton olvasható |
| **F1 – szerver MVP** | `ws-server` ingest + SQLite + egyszerű webes oldal; Docker a NAS-on | az állomás adatai megjelennek a böngészőben |
| **F2 – energiaellátás** | TP4056 (R_PROG csere) + akku + napelem + HT7833 próbanyákon; akkumérés, akku-védelmi logika; 2 hetes erkélyteszt | a görbén látszik, hogy a töltés fedezi a fogyasztást |
| **F3 – nyák + ház** | KiCad nyák v1 gyártás; OpenSCAD ház, napelem-tartó, sugárzásvédő; kültéri telepítés | az állomás kint, dobozban működik |
| **F4 – teljes UI** | Svelte + uPlot dashboard, statisztika, előrejelzés, riasztások; Tauri asztali app tálcaikonnal | az IM-hez hasonló élmény |
| **F5 – bővítések** | esőmérő, anemométer (ULP-számlálás), szélirány (AS5600), OTA | csapadék- és széladatok a felületen |

---

## 10. Beszerzési lista (a meglévőkön felül)

| Tétel | Db | Megjegyzés |
|---|---|---|
| HT7833 LDO (SOT-89) | 2 | alternatíva: RT9080-33, ME6211C33 |
| AO3401 P-FET, 2N7002 N-FET (SOT-23) | 5 / 3 | perifériakapcsoló, töltéstiltó |
| SS14 Schottky-dióda | 2 | napelem-bemenet, fordított polaritás ellen |
| Kondenzátorok: 470 µF low-ESR, 10 µF, 100 nF | | táp-puffer a Wi-Fi áramcsúcsokhoz |
| Ellenállások: 1 M, 470 k, 100 k, 10 k, 4,7 k, 4,7–5,6 k (R_PROG) | | |
| 10 k NTC (B3950) | 2 | doboz/akku hőmérséklet |
| Női tüskesorok, JST-XH csatlakozók + krimpelt kábelek, csavaros sorkapcsok | | |
| Csúszókapcsoló, IP67 nyomógomb (12 mm) | 1 / 1 | |
| PG7 tömszelence, GX12 4 pólusú csatlakozók | 4 / 3 | |
| M3 beültethető menetes betétek, rozsdamentes M3/M4/M5 csavarok, M4 menetes szár | | |
| ASA (vagy PETG) fehér + TPU filament | | |
| Szilikagél tasakok, 2 mm akrillap, védőlakk | | |
| **Márkás 18650 cellák** (Samsung 35E, LG MJ1, Molicel P28A) | 2 | **szükséges** a kültéri telepítéshez (F3); az UltraFire cellák csak asztali próbára |
| Tolómérő | 1 | az ESP32 sortávolságának és a ház méreteinek felvételéhez (ha még nincs) |
| Opcionális: bq24074 töltőmodul, AS5600, reed-kapcsolók, 608 csapágyak, neodímium mágnesek | | F5-höz |

Mérőeszköz: egy USB-s árammérő vagy µA-mérésre alkalmas multiméter elengedhetetlen az F0 és F2 fázisban.

---

## 11. Kockázatok és gyakori hibák

1. **Magas alvóáram** a fejlesztőlap miatt → 3V3 lábas táplálás, LED eltávolítása, mérés; végső esetben alacsony fogyasztású lap.
2. **Hamis kapacitású cellák** → mérés, márkás cellák.
3. **Töltés fagyban** → töltéstiltó kör vagy bq24074.
4. **Pontatlan hőmérséklet** (önmelegedés, napsütés) → sugárzásvédő, a doboztól távol; kalibrálás egy referencia-hőmérővel a szerveren.
5. **Bepárásodás a dobozban** → kábelek alulról, szellőzőmembrán, szilikagél, védőlakk.
6. **PLA deformálódása** → ASA/PETG.
7. **Visszatáplálás az I2C-n** kikapcsolt perifériáknál → az I2C lábak alvás előtt nagyimpedanciásak; a felhúzó ellenállások a kapcsolt tápon vannak.
8. **Két stabilizátor ütközése USB-s programozáskor** → `JP1` nyitva.
9. **Wi-Fi gyenge jel a kertben** → RSSI figyelése a felületen; szükség esetén külső antennás ESP32 (pl. ESP32-WROOM-32U) vagy egy Wi-Fi-jelismétlő.
