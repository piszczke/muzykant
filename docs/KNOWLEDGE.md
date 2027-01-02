# muzykant: baza wiedzy

Stan na 2026-12-28. Ten plik mówi „dlaczego”. Krótkie reguły pracy dla agentów są w `AGENTS.md`.

Oznaczenia: **[sym]** to wynik symulacji lub próbnej kompilacji zrobionej przy pisaniu tego dokumentu, **[prop]** to propozycja startowa do skorygowania na prawdziwym instrumencie. Reszta ma źródło w rozdziale 14.

## 1. Decyzje w skrócie

| Temat | Wybór | Dlaczego |
|---|---|---|
| Forma | Natywna apka na Windows, jeden plik `.exe` | Bezpośredni dostęp do mikrofonu, później do interfejsów wielokanałowych i czujników. Bez HTTPS, JS i obróbki dźwięku przez przeglądarkę |
| GUI | `egui`/`eframe` na `wgpu` | Całość w Ruście, tryb natychmiastowy pasuje do przyrządów pomiarowych, a agent może sam klikać w apkę przez `egui_mcp` |
| Audio | `cpal`; w razie kłopotów z ulepszaczami Windows: crate `wasapi` z opcją RAW | `cpal` 0.18.2 nie ustawia trybu RAW, `wasapi` 0.28 potrafi |
| Rdzeń | Osobny crate `muzykant-core` bez I/O | Testuje się bez mikrofonu; używają go GUI, CLI i ewentualna wersja web |
| Dane | SQLite + surowe nagrania WAV | Stare runy da się przeliczyć nowszym algorytmem |
| Docker/WSL | Budowanie, testy, CI i Grafana; nie samo GUI | Kontener nie ma mikrofonu ani GPU Surface bez obejść. WSLg przekazuje dźwięk przez RDP, co nadaje się do próby, nie do pomiaru |
| Plan B | Ten sam kod jako WASM w przeglądarce (rozdział 10) | Gdy ważniejszy okaże się dostęp z telefonu |

## 2. Co budujemy

Praca idzie w **runach**. Każdy run to komplet pomiarów z datą, urządzeniem i wersją algorytmu.

1. **Diagnoza (run 0).** Apka prowadzi przez 88 klawiszy. Wynik: odchyłka i procent rozstrojenia, rozjazd chóru, inharmoniczność, lista podejrzanych strun.
2. **Plan.** Krzywa docelowa dla tego konkretnego instrumentu, kolejność pracy, decyzja o przejściu zgrubnym.
3. **Strojenie.** Karta akcji, igła, zoom na chór strun, mapa klawiszy.
4. **Weryfikacja.** Nowy run i porównanie z poprzednimi.

Wymagania mierzalne **[prop]**:

- wodospad: cel 60 fps, minimum 30 fps, czyli p95 czasu klatki < 33 ms na Surface
- rdzeń na danych syntetycznych: p95 błędu < 0,3 centa od A0 do C8
- prawdziwe pianino: trzy uderzenia tego samego klawisza w ±0,5 centa (C2–C7)
- opóźnienie igły: < 150 ms od C4 w górę, < 400 ms w basie
- pełna diagnoza < 15 minut, autozapis po każdym klawiszu, wznowienie po przerwie

## 3. Teoria, której nie wolno pomylić

### 3.1 Centy i procenty

`cents = 1200 · log2(f_zmierzona / f_docelowa)`. Półton ma 100 centów, więc **1 cent = 1% półtonu**. Procent rozstrojenia nie wymaga wymyślania skali.

- `offset`: odchyłka klawisza od krzywej docelowej, ze znakiem (mediana strun)
- `spread`: rozjazd strun w chórze (najwyższa minus najniższa)
- **rozstrojenie klawisza [%] = max(|offset|, spread), obcięte do 100**; UI pokazuje, która składowa przeważyła
- **wynik instrumentu = % klawiszy w tolerancji**. To zwykłe SLI, więc cel zapisujemy jako SLO, np. „95% klawiszy ma |offset| ≤ 2 i spread ≤ 1”

| Rozstrojenie | Stan | Co robi apka **[prop]** |
|---|---|---|
| 0–2% | w tolerancji | nic |
| 2–5% | lekkie | korekta |
| 5–20% | wyraźne | normalne strojenie |
| > 20% | duże | najpierw przejście zgrubne (3.6) |

### 3.2 Inharmoniczność

Struna jest sztywna, więc jej składowe (partiale) leżą wyżej niż wielokrotności podstawy:

`f_n = n · F0 · sqrt(1 + B·n²)`, gdzie `B = π³·E·d⁴ / (64·T·L²)`

W całej skali B mieści się mniej więcej w 1e-5…1e-2. Dla typowego przebiegu B (parametry z pracy Rigauda i in.) partiale uciekają o tyle centów **[sym]**:

| Nuta | B | partial 2 | partial 4 | partial 8 |
|---|---|---|---|---|
| A1 | 7e-5 | +0,2 | +1 | +4 |
| A3 | 2,4e-4 | +0,6 | +3 | +13 |
| A4 | 7e-4 | +1,8 | +9 | +38 |
| A5 | 2,2e-3 | +5,6 | +28 | +110 |
| C8 | 2,6e-2 | +64 | – | – |

Wnioski dla kodu:

- grzebień `n·f0`, autokorelacja i YIN zawyżają wynik na sztywnych strunach; trzeba dopasowywać parę (F0, B)
- działa to też w drugą stronę: z partiali 3–12 odtwarzamy podstawę basu, której mikrofon laptopa nie słyszy

### 3.3 Krzywa docelowa

Czyste `440 · 2^(n/12)` to zły cel. Stroiciel ustawia oktawy tak, żeby nie dudniły partiale, a te są podniesione, więc bas ląduje niżej, a wiolin wyżej (krzywa Railsbacka).

Algorytm v1, za Rigaud, David, Daudet (2013):

1. Zmierz B każdego klawisza w runie 0. Wygładź `log B` osobno dla strun owijanych i gładkich, bo na przejściu jest skok.
2. Typ oktawy: `rho(m) = 1.75 · (1 − erf((m − 60)/25)) + 1`, m = numer MIDI. Daje ok. 4,4 na dole, 2,75 przy C4, 2,1 przy A4 i 1 na górze.
3. Partial 2ρ niższej nuty ma się pokryć z partialem ρ wyższej: `F0(m+12)/F0(m) = 2·sqrt((1 + 4ρ²·B(m)) / (1 + ρ²·B(m+12)))`.
4. Start w A4, dalej w górę i w dół; nadmiar oktawy rozłożony równo na 12 półtonów.
5. Krzywą podajemy dla pierwszego partiala, `f_1 = F0·sqrt(1 + B)`. Cel dla partiala k: `f_k = f_1 · k · sqrt((1 + B·k²) / (1 + B))`.

Dla modelowych instrumentów wychodzi A0 od −13 do −36 centów i C8 ok. +26 względem równej temperacji **[sym]**. Tyle błędu na skrajach zrobiłby zwykły stroik chromatyczny.

### 3.4 Chór strun, czyli „która struna”

- Domyślny podział: A0–A♯1 po 1 strunie, B1–G♯3 po 2, A3–C8 po 3 (razem 214). Każdy model ma inne granice, więc **mapa strun jest edytowalną częścią profilu instrumentu**.
- **Jeden mikrofon i trzy otwarte struny nie powiedzą, która struna jest zła.** Pokażą tylko, że są np. trzy wysokości. Są trzy wyjścia:
  1. Kliny: brzmi jedna struna naraz. Pewne, od tego zaczynamy.
  2. „Rusz kołkiem”: szczyt widma, który się przesunął, należy do ruszanej struny. Dobre do zgrubnej pracy bez klinów (technikę opisuje instrukcja TuneLab).
  3. Przetwornik przy każdej strunie (rozdział 11).
- Dwie struny widać osobno dopiero przy różnicy ok. `2/T` Hz (okno Hanna długości T). Wyższy partial działa jak lupa. Dla A4, partiala 4 i okna 2 s rozjazd ±2 centy daje trzy osobne szczyty, przy ±1 centa już nie zawsze **[sym]**.
- Struny są sprzężone przez mostek. Po odsłonięciu wszystkich wysokość chóru może się lekko przesunąć, dlatego na końcu zawsze jest pomiar całego chóru.

### 3.5 Dudnienia do kontroli słuchem

Równa temperacja, A4 = 440 Hz, bez inharmoniczności:

| Interwał | Pokrywające się partiale | Dudnienie |
|---|---|---|
| F3–A3 tercja wielka | 5:4 | 6,9 Hz |
| A3–D4 kwarta | 4:3 | 1,0 Hz |
| A3–E4 kwinta | 3:2 | 0,7 Hz (za wąska) |
| F3–D4 seksta wielka | 5:3 | 7,9 Hz |

Apka powinna liczyć te wartości ze zmierzonych partiali, nie z tabeli.

### 3.6 Przejście zgrubne (pitch raise)

Gdy podnosisz cały instrument, wcześniej nastrojone struny opadają, bo rama i skrzynia uginają się pod większym naciągiem. Dlatego podciąga się z zapasem. Jeden z praktyków podaje dla starszych instrumentów 10% podniesienia w basie, 30% w środku i 36% w wiolinie, czyli przy −30 centach zapas ok. 3, 9 i 11 centów. Autor innej aplikacji zmierzył na jednym pianinie ok. 50% w wiolinie, więc to zależy od egzemplarza.

Dla nas: zacznij od tych trzech wartości, a po każdym runie policz rzeczywiste opadanie w każdej sekcji i użyj go w następnym. Limit zapasu musi być ustawieniem z ostrożną wartością domyślną.

### 3.7 Kołek i naciąg

- Naciąg rośnie dwa razy szybciej niż wysokość: +10 centów to +1,2% naciągu, półton to +12% **[sym]**.
- W modelu idealnej struny 1 cent przy A4 to ok. 0,05° obrotu kołka, czyli ok. 0,25 mm na końcu klucza 30 cm; w wiolinie dwa razy mniej **[sym]**. Tarcie i skręcanie kołka zmieniają to w praktyce, ale skala jest jasna: igła potrzebuje zakresu ±5 centów i spokojnego wygładzania.
- W prawo (zgodnie z zegarem) = wyżej.

### 3.8 Bezpieczeństwo (twarde wymagania produktu)

- **Strażnik złego kołka.** Użytkownik kręci, a wysokość wskazanej struny się nie zmienia: STOP przy drugim uderzeniu bez reakcji, a do pierwszej reakcji kroki po najwyżej 5 centów ([ADR 0005](adr/0005-straznik-i-limity.md)). Kręcenie nie tym kołkiem to prosta droga do zerwania struny.
- Ostrzeżenie, gdy struna jest wyraźnie ponad celem, i blokada akcji ponad ustawiony limit.
- Instrument niżej o ok. pół tonu lub z rdzą na strunach: apka zaleca najpierw ocenę stroiciela.
- Okulary ochronne na liście startowej strojenia.
- Krzywa dalej niż 100 centów od stroju równomiernego nie może być celem ([ADR 0010](adr/0010-bezpieczenstwo-aplikacji.md)).

### 3.9 Notacja: H to nie B

W polskiej notacji **H = angielskie B, a B = A♯**. Pomyłka oznacza strojenie złej struny. W kodzie używamy wyłącznie numeru klawisza 1–88 (A4 = 49, MIDI 69). Nazwy powstają dopiero w UI: domyślnie po polsku (a¹, c², H₁), opcjonalnie A4/C5/B1. Ten dokument używa zapisu angielskiego.

## 4. Pomiar

### 4.1 Potok

1. 48 kHz, mono, `f32`, bufor kołowy.
2. Filtr górnoprzepustowy ok. 20 Hz, wykrywanie przesterowania i ciszy.
3. Automat stanów uderzenia: cisza → atak (pierwsze ok. 100 ms pomijamy) → pomiar → podtrzymanie wyniku → wybrzmienie.
4. Klawisz jest znany (tryb prowadzony), szukamy w ±200 centów.
5. Zgrubnie: siatka (odchyłka × B) na krótkim oknie 0,3 s. Dokładnie: interpolacja szczytów na długim oknie.
6. Odporne dopasowanie prostej: `(f_n/n)² = F0² + F0²·B·n²`, odrzucanie odstających.
7. Zoom na wybrany partial (heterodyna + decymacja): liczba strun i `spread`.
8. Zdarzenie `Measurement` z pewnością odczytu.

### 4.2 Parametry startowe [sym]

Jedna struna, mikrofon ucinający pasmo poniżej 200 Hz, szum pokoju i przydźwięk 50 Hz, SNR 20 dB, 18 klawiszy po 24 próby:

| Klawisze | Partiale | Okno | 95% błędów poniżej |
|---|---|---|---|
| A0–B1 | 3–14 | 1,0 s | 0,22 centa |
| C2–B2 | 2–10 | 0,6 s | 0,10 |
| C3–B4 | 1–8, od C4 1–6 | 0,6 s | 0,08 |
| C5–B5 | 1–4 | 0,3 s | 0,05 |
| C6–C8 | 1 | 0,3 s | 0,04 |

Wniosek: jeśli mikrofon da ok. 20 dB odstępu od szumu, nie on będzie wąskim gardłem, tylko chór strun, akustyka pokoju i ręka na kluczu. Prawdziwy instrument wypadnie gorzej niż symulacja, dlatego fazy 1–3 (rozdział 12) sprawdzają to na nagraniach.

Dwie pułapki, które wyszły w symulacji: zgrubne szukanie na długim oknie gubi szczyty w wiolinie (szczyt węższy niż krok siatki), a powyżej C6 drugi partial tylko przeszkadza.

Trzecia wyszła przy przygotowaniu fazy 1 (`dsp_version` 2): ocena w zgrubnym szukaniu nie może się nasycać. Obcięta na 52 dB nad szumem robiła płaski szczyt i przy czystym nagraniu (SNR od ok. 35 dB, np. po kablu) coraz więcej klawiszy nie dawało odczytu. Teraz liczy się względem najgłośniejszego partiala. Bramka ma SNR 20 dB i tego nie widziała, więc czyste nagrania mają osobny test. **[sym]**

Czwarta dotyczy chóru (`dsp_version` 3): po rozdzieleniu strun nie wolno liczyć wysokości tylko z tych partiali, w których widać je osobno, bo to często same wysokie i podstawa wychodzi z ekstrapolacji. Struny ustawiamy względem wysokości zmierzonej wprost. Na 592 uderzeniach chóru z rozjazdem kilku centów odrzuceń było 90, jest 1, a największy błąd poza zakres strun spadł z 19 do 3 centów. **[sym]** Odczyt całego chóru rozjechanego o kilka centów i tak ma niepewność ok. 3–4 centów (p95 od środkowej struny), więc cel ±1 cent wymaga klinów.

### 4.3 Lekcje z prawdziwego pianina

Otwarty stroik `pianito` (Rust, terminal, MIT) opisał test na starym pianinie z mikrofonem laptopa. Każdy punkt to przypadek testowy dla nas:

- struny jednego klawisza rozjechane o medianę 19 centów: jedna „wysokość” wtedy nie istnieje
- klawisz oktawę niżej czytany jako nastrojony
- pianino niższe o półton wypadło poza okno szukania ±100 centów
- zapis po wybrzmieniu wpisywał 0,0 centa, czyli fałszywy sukces
- partiale poprzedniego, jeszcze brzmiącego klawisza psuły dopasowanie
- skraj basu ginął w przydźwięku pokoju, a góra powyżej F♯7 nie dawała odczytu
- przejście 88 klawiszy męczy, więc bez autozapisu praca przepada

### 4.4 Zegar i mikrofon

Dokładność częstotliwości zależy od zegara przetwornika i odstępu od szumu, nie od „płaskości” mikrofonu. Błąd zegara 100 ppm to tylko 0,17 centa. Lepszy mikrofon daje mniej szumu i więcej partiali w basie.

## 5. Wizualizacja

- **Wodospad pada na klawiaturę.** Oś X to 88 równych kolumn (skala log), po 12 podkolumn. Podstawa dźwięku trafia dokładnie w swój klawisz, partiale w klawisze o oktawę, duodecymę i dalej.
- Nad wodospadem żywe widmo (histogram) jak w odbiornikach SDR.
- Drugi wodospad: zoom ±50 centów wokół mierzonego partiala. Każda struna to osobna pionowa linia, więc widać, jak jedzie do celu.
- Parametry: FFT 16384, krok 800 próbek (60 fps) lub 1600 (30 fps). Tekstura kołowa, jeden nowy wiersz na klatkę przez `TextureHandle::set_partial`; bez własnych shaderów na start.
- Kolory: paleta typu magma lub inferno, równomierna percepcyjnie; „SDR classic” jako opcja.
- **Igła**: zakres ±50, automatyczne przejście na ±5 blisko celu, tłumienie krytyczne, Hz z 2 miejscami i centy z 1. Przezroczystość pokazuje pewność odczytu. Obok stroboskop z fazy heterodyny: najczulszy wskaźnik ostatniego centa.
- **Mapa klawiszy**: kolor = odchyłka, ramka = bieżący klawisz, przełącznik run / różnica między runami.

Sprawdzone **[sym]**: prototyp egui z widmem, wodospadem, mapą, igłą i kartą akcji trzyma ok. 40 fps na dwóch rdzeniach serwera **bez karty graficznej**, więc minimum 30 fps na Surface z GPU jest realne. Zrzut z tego prototypu, na danych syntetycznych: `docs/ui-szkic.png`.

### Pomoc i podgląd

- **Skala dB** przy widmie jest w dBFS: 0 dB to sinus na pełnej skali wejścia. Automatyczne wzmocnienie przesuwa kreski, ale liczby są prawdziwe. Bez kalibracji mikrofonu to nie są decybele głośności.
- **Pięciolinia** pokazuje klawisz rozpoznany spośród wszystkich (`muzykant-core::heard`): grzebień z alikwotami sztywnej struny i karą za dźwięk oktawę niżej. To podgląd. Nie trafia do bazy i nie służy do strojenia, zgodnie z regułą 1 z `AGENTS.md`. W syntezie najwyżej 1 błąd na 88 klawiszy, także przy odstrojeniu ±25 centów **[sym]**. Klawisz `P` ją chowa, a wodospad przejmuje miejsce. Wybór pamięta `settings.json`.
- **Zakres klawiatury** (`KeyRange`) należy do mapy strun pianina. Klawisze spoza zakresu nie są „brakującym odczytem”. Wybór dla samego miernika leży w `settings.json` obok bazy.

### Ciemny motyw

| Rola | Kolor | Kontrast na tle |
|---|---|---|
| tło / panel / linie | `#090B11` / `#11151F` / `#242B3B` | – |
| tekst | `#E8ECF5` | 16,6:1 |
| tekst drugorzędny | `#8B95AA` | 6,5:1 |
| za nisko | `#4DA3FF` | 7,5:1 |
| za wysoko | `#FF8A4C` | 8,4:1 |
| w tolerancji | `#2DD4A7` | 10,4:1 |

Para niebieski–pomarańczowy jest czytelna przy daltonizmie. Kolor nigdy nie jest jedynym nośnikiem: zawsze jest znak i czasownik. Karta akcji ma być czytelna z 1,5 m, bo ręce są na kluczu.

## 6. Akcje strojenia

Jedna struktura w rdzeniu, z niej powstaje tekst, dźwięk i zapis w bazie:

```json
{
  "key": 49, "string": 2, "of": 3,
  "op": "tighten", "delta_cents": 6.4,
  "mutes": [1, 3],
  "target": { "partial": 2, "hz": 880.94 },
  "tolerance_cents": 1.0,
  "next": { "key": 49, "string": 1, "op": "match_unison" }
}
```

Na ekranie: „a¹, struna środkowa. **Naciągnij** o 6,4 centa. Kliny: lewa i prawa. Potem: struna lewa do unisonu”.

Kolejność: oktawa temperacyjna F3–F4, potem w górę do C8, potem w dół do A0. W chórze: środkowa do celu, lewa do środkowej, prawa do środkowej, pomiar całości.

Stan w kodzie (etap 4):

- Lewa i prawa struna celują w zmierzoną wysokość środkowej, a nie w krzywą.
- Po każdej strunie apka czeka na potwierdzenie klinów, a potem na nowe uderzenie. Inaczej wybrzmiewająca poprzednia struna mogłaby zaliczyć następną.
- Progi strażnika: [ADR 0005](adr/0005-straznik-i-limity.md).
- Struna, której kołek ruszano, musi wytrzymać dwa mocne uderzenia bez dotykania klucza. Po ostatniej strunie kliny wychodzą i apka mierzy cały klawisz ([ADR 0007](adr/0007-proba-trzymania.md)). Nowa diagnoza po strojeniu nadal jest potrzebna, bo pokazuje, co opadło później.
- Zakres do wyboru: całość, oktawa F3–F4, najgorsze klawisze z diagnozy albo od–do. Z taśmą filcową najpierw idą wszystkie struny środkowe, potem boczne ([ADR 0008](adr/0008-zakres-strojenia.md)).
- Po każdym uderzeniu apka gra krótki sygnał, a pedał do przewracania stron potwierdza kliny. Własnych sygnałów nie bierze za uderzenia ([ADR 0009](adr/0009-sygnaly-i-pedal.md)).
- Wykres odchyłek 88 klawiszy w kolumnach klawiatury: w podsumowaniu diagnozy i po strojeniu („przed i po”). Wynik klawisza po strojeniu to średnia z jego strun zmierzonych osobno.
- Pasek postępu z szacowanym czasem do końca: mediana ostatnich 20 kroków razy to, co zostało. Mediana pomija przerwy.
- Widok z daleka (`W`, na padzie Menu): polecenie i igła na całym ekranie, bez wodospadu, bo przy kluczu nikt na niego nie patrzy.
- Na Windows całą apką steruje też pad Xbox, więc nikt nie dotyka komputera i nie wprawia go w drgania. STOP potwierdza się tylko przy komputerze ([ADR 0011](adr/0011-pad.md)).
- Wskazanie struny bez klinów, po ruchu szczytu, jest w rdzeniu (`moved_string`), ale ekran go jeszcze nie używa.

## 7. Pomysły ponad wymagania

**Warto od razu**

- Tryb bez rąk: samo przejście dalej po utrzymaniu tolerancji, sygnał dźwiękowy, pedał do przewracania nut jako „dalej”. Zrobione, kliny nadal trzeba potwierdzić.
- Źródło wejścia do wyboru: mikrofon, plik WAV, syntezator. Bez tego agent i CI nie sprawdzą niczego.
- Ponowna analiza starych runów po zmianie algorytmu.
- Zgłoszenie złego odczytu (`Z`): WAV i JSON w folderze `zgloszenia`. Takie nagranie staje się testem, zanim powstanie poprawka.

**Gdy działa strojenie**

- Wykrywanie kołków, które nie trzymają (`muzykant-core::drift`): klawisz, który spadł o ponad 5 centów bardziej niż sąsiedzi od ostatniego strojenia lub diagnozy. Całe pianino zmienia się z wilgotnością, więc liczy się różnica względem mediany okolicy (±6 klawiszy). Strunę apka wskazuje tylko wtedy, gdy w dwóch strojeniach była mierzona sama. Próg 5 centów nie jest sprawdzony na prawdziwym pianinie.
- Zapas przy przejściu zgrubnym uczony z własnych runów (3.6).
- Wykrywanie fałszywych dudnień: pojedyncza, wyciszona po bokach struna i tak faluje, czyli wada struny lub mostka, nie stroju.
- Temperacje historyczne (Werckmeister III, Vallotti, Kirnberger) i A4 od 415 do 442.
- Kontrola słuchem: apka podaje interwał, oczekiwane dudnienie i ocenia zmierzone.

**Fanaberie**

- Dziennik klimatu: ESP32 z czujnikiem wilgotności, korelacja z dryfem stroju w Grafanie.
- Budżet błędu stroju: alert, gdy SLO pianina spada.
- Raport „przed i po” w HTML lub PDF.
- Podgląd brzmienia krzywej docelowej, zanim ruszysz kołek (synteza ze zmierzonych partiali).

## 8. Architektura

```mermaid
flowchart LR
  subgraph win["Windows: muzykant.exe"]
    src["Mikrofon / interfejs USB / WAV / syntezator"] --> cap["wątek audio"]
    cap -->|bufor kołowy| dsp["wątek DSP: muzykant-core"]
    dsp -->|wiersze widma| ui["GUI: egui + wgpu"]
    dsp -->|pomiary| st["sesja i akcje"]
    st --> ui
    st --> db[("SQLite + WAV")]
  end
  st -. "OTLP, opcjonalnie" .-> graf["Grafana w Dockerze"]
  db --> cli["muzykant-cli: analiza i raporty"]
```

```text
crates/
  muzykant-core/    DSP, inharmoniczność, krzywa, akcje; zero I/O
  muzykant-synth/   generator dźwięków o znanej prawdzie (F0, B, struny, szum)
  muzykant-store/   SQLite, migracje, pliki WAV
  muzykant-app/     eframe/egui, audio, wątki
  muzykant-cli/     analyze, replay, report, bench
lab/                notatniki Python do prototypów algorytmów
docs/               KNOWLEDGE.md, ROADMAP.md, adr/
```

Bazę obsługuje osobny wątek (`keeper`), więc wolny dysk nie zatrzymuje obrazu, a zamknięcie okna czeka na dokończenie zapisu. Wątek audio tylko kopiuje próbki do bufora. DSP publikuje gotowe wiersze i zdarzenia. GUI niczego nie liczy.

### Wersje sprawdzone w crates.io 2026-12-27

| Rola | Crate |
|---|---|
| GUI | `eframe`/`egui` 0.38.1, `egui_plot` 0.39.0, testy `egui_kittest` 0.38.1 |
| Audio | `cpal` 0.18.2, `wasapi` 0.28.0, bufor `rtrb` 0.4.1, WAV `hound` 3.5.1 |
| DSP | `realfft` 3.5.1, `rustfft` 6.4.1 |
| Dane | `rusqlite` 0.43 (tej wersji wymaga `rusqlite_migration` 2.9.0; 0.44 się z nią nie zbuduje), `serde` 1.0 |
| Obserwowalność | `tracing` 0.1, `opentelemetry` i `opentelemetry-otlp` 0.33.1 |
| Testy | `proptest` 1.12.0, `criterion` 0.8.2, `insta` 1.49.0, `cargo-nextest` |
| Czujniki | `serialport` 4.10.1 |

Rust co najmniej 1.95 (wymaga tego egui 0.38), edycja 2024.

**Uwaga na egui.** API zmienia się co wydanie, a modele językowe znają stare. Od 0.34 aplikacja implementuje `App::ui(&mut self, ui, frame)` zamiast `update(ctx, frame)`, a `SidePanel` i `TopBottomPanel` zastąpił `Panel`. Przypnij wersję i sprawdzaj docs.rs. `eframe` 0.38.1 używa `wgpu` 30, choć w crates.io jest już 31; nie dodawaj własnej wersji, korzystaj z `eframe::wgpu`.

Odrzucone na teraz: Tauri i Dioxus (na desktopie domyślnie webview, więc strumień klatek szedłby przez most do JS), Iced i Slint (dobre, ale mniej gotowych narzędzi do wykresów na żywo i do testowania apki przez agenta).

### Dane

- `piano`: marka, model, mapa strun, A4, uwagi
- `run`: rodzaj (diagnoza, zgrubny, dokładny, weryfikacja), A4, temperacja, krzywa, urządzenie, `dsp_version`, temperatura, wilgotność
- `strike`: klawisz, struna lub cały chór, `f1_hz`, `b`, `spread`, pewność, partiale, ścieżka WAV
- `curve`: wersja algorytmu, parametry, 88 punktów
- `action`: struna, cel, wysokość przed i po, wynik (cel osiągnięty lub powód STOP), czas
- `skipped_key`: klawisze pominięte w runie

W bazie trzymamy Hz (`f64`). Centy liczymy z Hz i krzywej, bo krzywa może się zmienić.

## 9. Praca, Docker, CI

**Pętla dla agenta (WSL).** Wersja linuksowa z `--input synth`, okno przez WSLg. Z funkcją `eframe/inspection` i zmienną `EGUI_INSPECTION=1` serwer `egui_mcp` pozwala agentowi czytać drzewo widżetów, klikać i robić zrzuty działającej apki:

```bash
cargo install --git https://github.com/rerun-io/kittest_inspector egui_mcp
claude mcp add egui egui-mcp
EGUI_INSPECTION=1 cargo run -p muzykant-app --features eframe/inspection -- --input synth
```

**Pętla dla człowieka (Windows).** Kompilacja skrośna w WSL, a `.exe` uruchamiasz prosto z terminala WSL i masz prawdziwy mikrofon:

```bash
rustup target add x86_64-pc-windows-gnu && sudo apt install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu -p muzykant-app
./target/x86_64-pc-windows-gnu/release/muzykant.exe
```

Prototyp z `egui`, `cpal` i `wasapi` zbudował się tak na Linuksie do poprawnego pliku `.exe`; na samym Windows nie był jeszcze uruchamiany **[sym]**.

Buduj na mocniejszym komputerze albo w CI: crate `windows` w trybie release przekracza 1,9 GB RAM na jeden proces (sprawdzone 2026-12-28 w WSL z 3,6 GB), a CI zapisuje `.exe` jako artefakt `muzykant-windows`. Na Surface wystarczy skopiować jeden plik. Repo trzymaj w systemie plików WSL, nie w `/mnt/c`.

**Docker**

- obraz z narzędziami (Rust, MinGW, nextest, cargo-deny) wspólny dla devcontainera i CI
- `compose.yml` z `grafana/otel-lgtm` (porty 3000, 4317, 4318): Grafana, Prometheus, Loki i Tempo w jednym kontenerze, przeznaczone do dewelopmentu
- metryki: `muzykant_frame_seconds`, `muzykant_dsp_seconds`, `muzykant_audio_xruns_total`, `muzykant_key_offset_cents{piano,run,key}`; run jako ślad, klawisz jako span

**CI na GitHub Actions**

1. Linux w kontenerze: fmt, clippy, testy, test dokładności, zrzuty UI z `egui_kittest`.
2. `windows-latest`: budowa `.exe` (MSVC) jako artefakt; scalenie z `feat` samo publikuje wydanie ([ADR 0013](adr/0013-automatyczne-wydania.md)).
3. `cargo-deny` (licencje i podatności), Renovate.

**Dane testowe**

- syntetyczne z `muzykant-synth`: główna bramka, znana prawda, brak plików w repo
- Salamander Grand Piano (CC BY 3.0, 48 kHz/24 bit, co małą tercję)
- University of Iowa MIS: pojedyncze dźwięki fortepianu
- własne nagrania z runów, przez Git LFS lub poza repo
- niezależny punkt odniesienia: `pianito analyze plik.wav`

## 10. Plan B: przeglądarka

Kiedy wybrać: gdy S24 ma mierzyć bez instalacji albo apka ma działać pod adresem. Ten sam prototyp egui kompiluje się do `wasm32-unknown-unknown` **[sym]**.

- Mikrofon: `getUserMedia` z `echoCancellation`, `noiseSuppression` i `autoGainControl` ustawionymi na `false`. Chrome bez włączonego tłumienia echa nie rusza sprzętowej redukcji szumów, więc ulepszenia dźwięku trzeba wyłączyć ręcznie w Windows.
- Poza `localhost` mikrofon wymaga HTTPS: telefon w LAN potrzebuje certyfikatu (Caddy, mkcert lub Tailscale).
- WSL 2 w trybie NAT nie jest widoczny w sieci lokalnej. Potrzebne `networkingMode=mirrored` (Windows 11 22H2+) z regułą zapory Hyper-V albo `netsh portproxy`.
- Wydajność nie jest problemem: okno, FFT 16384 i mapowanie na 2048 kolumn w Rust→WASM to ok. 64 µs na klatkę, czyli 0,4% budżetu 60 fps (serwer 2,3 GHz) **[sym]**.
- Test e2e bez mikrofonu: Chrome z flagami `--use-fake-device-for-media-stream --use-file-for-fake-audio-capture=plik.wav`. Dźwięk A4 +7 centów został odczytany jako +7,0 **[sym]**.

## 11. Sprzęt

Zaczynamy od rejestratora **Zoom H1n**, który już jest. Nic nie kupuj przed bramką po fazie 3, a klucz i kliny dopiero przed fazą 5. Ustawienia i protokół nagrań: 12.1. Ceny orientacyjne z polskich sklepów, grudzień 2026.

| Faza | Sprzęt | Koszt | Co daje |
|---|---|---|---|
| 0–4 | Zoom H1n, statyw, kabel mini-jack | 0 zł, ew. kabel | Nagrania WAV 24 bit, na żywo przez USB w 16 bitach |
| 2–3, opcjonalnie | Kliny gumowe | 7–15 zł za sztukę | Nagranie pojedynczych strun |
| 5 | Klucz, kliny, taśma filcowa, szczypce Pappsa, okulary ochronne | ok. 260 zł (sam zestaw Thomann 215 zł) | Bez tego nie ma akcji „która struna” |
| 6a–6d | UMIK-1, przetworniki, interfejsy, lepszy klucz | tabela w 12.7 | Pełniejszy bas, potem osobny kanał na strunę |
| później | ESP32 + czujnik temperatury i wilgotności | kilkadziesiąt zł | Dryf stroju a klimat |

UMIK-1 to opcja: pasmo od 20 Hz, plik kalibracyjny, praca po USB bez sterowników. Szum własny ma dość wysoki, ok. 29 dB(A), więc pomaga na brak basu, a nie na szum. Przetwornik gitarowy (single-coil na statywie) słyszy jedną strunę i ignoruje hałas pokoju, a trzy naraz obejmują cały chór bez klinów.

O przetwornikach magnetycznych: stalowe struny działają na nie jak w gitarze, a rdzeń strun owijanych też jest stalowy. Pułapki: magnes zbyt blisko ciągnie strunę i fałszuje wynik, uzwojenie zbiera przydźwięk 50 Hz (pomaga humbucker), a miejsce przyłożenia decyduje, które partiale słychać. Układ „przetwornik na strunę” opisuje patent US 6479738; przed komercjalizacją sprawdź jego status.

Odradzam na start wibrometr laserowy (koszt) i czujnik kąta na kluczu do pomiaru centów (potrzebne setne części stopnia). Czujnik ruchu klucza przyda się najwyżej strażnikowi złego kołka.

**Mikrofon Surface i S24** to zapas, nie punkt wyjścia. Porównasz je z H1n zestawem krótkim z 12.1: liczba partiali ponad szumem i rozrzut trzech odczytów. Wystarczają, jeśli rozrzut mieści się w ±0,5 centa od C2 do C7. Na S24 użyj rejestratora, który zapisuje WAV bez redukcji szumów.

## 12. Fazy i etapy

**Zasada:** najpierw testy na sprzęcie, który już jest (Zoom H1n), od źródła o znanej odpowiedzi do najtrudniejszego. Strojenie i zakupy dopiero, gdy pomiar jest wiarygodny.

```mermaid
flowchart LR
  F0["0. Przygotowanie"] --> F1["1. Syntezator<br/>czy program liczy dobrze"]
  F1 --> F2["2. Nastrojone pianino<br/>czy pomiar działa na strunach"]
  F2 --> F3["3. Moje pianino<br/>diagnoza"]
  F3 --> B{"Bramka:<br/>czy H1n wystarcza?"}
  B --> F4["4. Pomiar na żywo"]
  F4 --> F5["5. Pierwsze strojenie"]
  F5 --> F6["6. Setup profesjonalny"]
```

| Faza | Pytanie | Sprzęt | Koszt |
|---|---|---|---|
| 0 | Czy nagrania są czyste i powtarzalne? | H1n, statyw, kabel | 0 zł |
| 1 | Czy program liczy poprawnie? | syntezator + H1n | kabel mini-jack |
| 2 | Czy pomiar działa na prawdziwych strunach? | nastrojone pianino + H1n | 0 zł |
| 3 | W jakim stanie jest moje pianino? | moje pianino + H1n | 0 zł, ew. kliny |
| 4 | Czy to samo działa na żywo? | H1n przez USB | 0 zł |
| 5 | Czy umiem tym stroić? | klucz, kliny, szczypce Pappsa | ok. 260 zł |
| 6 | Co daje lepszy sprzęt? | UMIK-1, potem przetworniki | od ok. 480 zł |

### 12.1 Faza 0. Przygotowanie

Potrzebne w programie: `muzykant-cli analyze plik.wav`. GUI nie jest konieczne do faz 1–3.

```bash
muzykant-cli analyze plik.wav --set short               # zestaw krótki
muzykant-cli analyze plik.wav --set full                # 88 klawiszy
muzykant-cli analyze plik.wav --set full --strings 1    # syntezator
```

Nagranie całego pianina można od razu zapisać jako run i dostać raport (faza 3):

```bash
muzykant-cli import plik.wav --db ~/muzykant --piano "Moje pianino"
muzykant-cli report --db ~/muzykant            # ostatni run
muzykant-cli replay --db ~/muzykant            # ponowny pomiar nowszym algorytmem, baza bez zmian
```

Wynik `analyze`: poziom szumu, a dla każdego klawisza wysokość, rozrzut uderzeń, rozjazd chóru, liczba partiali i różnica między kanałami. Na końcu wspólne przesunięcie (w fazie 1 to stała kalibracji) i klawisze bez odczytu. Klawisze graj po kolei od dołu; pominięte lub nieczytelne uderzenie nie przesuwa reszty.

**Ustawienia Zoom H1n**

| Ustawienie | Wartość | Dlaczego |
|---|---|---|
| Format | WAV 48 kHz / 24 bit | MP3 odpada: kompresja usuwa słabe partiale |
| LO CUT | wyłączone | tnie bas |
| AUTO LEVEL | wyłączone | zmienia głośność w trakcie wybrzmienia |
| LIMITER | wyłączone | zniekształca atak |
| Poziom | szczyt ok. −12 dB przy mocnym uderzeniu | zapas przed przesterowaniem |

- Do testów nagrywaj na kartę i importuj plik. Przez USB H1n działa w 16 bitach, co wystarczy do pracy na żywo (faza 4).
- Częstotliwość próbkowania czytaj z nagłówka WAV. Potraktowanie pliku 44,1 kHz jak 48 kHz daje błąd 147 centów.
- H1n jest stereo. Licz z jednego kanału, drugi traktuj jako kontrolę: wyniki powinny być takie same.
- Ustaw H1n na statywie, 20–40 cm od strun, i zapisz pozycję. Nie kładź go na instrumencie.

**Protokół nagrania**

- **Zestaw krótki:** 10 klawiszy (A0, C1, C2, A2, A3, A4, A5, A6, F♯7, C8), po 3 średnie uderzenia, klawisz trzymany 4 s, 1 s przerwy.
- **Zestaw pełny:** 88 klawiszy od A0 do C8, po jednym uderzeniu.
- Na początku każdego pliku 5 s ciszy: to pomiar szumu.
- Nazwa: `RRRR-MM-DD_zrodlo_tor_zestaw.wav`, np. `2026-12-28_syntezator-pila_line_krotki.wav`.
- Obok plik `.json`: instrument, pozycja mikrofonu, temperatura, wilgotność, uwagi.

**Gotowe, gdy:** trzy próbne nagrania bez przesterowania, a `analyze` podaje poziom szumu i liczbę partiali.

### 12.2 Faza 1. Syntezator: test programu

Syntezator wyjdzie idealnie **tylko przy właściwej barwie i ustawieniach**. Barwa fortepianu to próbki prawdziwego instrumentu i często ma włączony stretch tuning, czyli celowe odchylenia na skrajach.

**Ustawienia syntezatora:** temperacja równa, A4 = 440 Hz, transpozycja 0, stretch tuning wyłączony, bez chorusa, vibrata, detune, pogłosu i drugiego oscylatora.

| Test | Barwa | Tor | Co sprawdza |
|---|---|---|---|
| 1A | fala piłokształtna | wyjście słuchawkowe → wejście LINE IN w H1n | sam program, bez akustyki |
| 1B | fala piłokształtna | głośnik → mikrofony H1n | co dodaje mikrofon i pokój |
| 1C | fortepian, stretch wyłączony i włączony | kabel | czy program widzi krzywą i inharmoniczność |

Dlaczego piła, a nie sinus: basu szukamy po wyższych partialach, a sinus ich nie ma. W symulacji sinus nie dawał odczytu dla A3 i niżej, a piła była czytana poprawnie od A0 do C8.

Zacznij od małej głośności, bo wyjście słuchawkowe łatwo przesteruje wejście.

**Czego się spodziewać**

- Wszystkie klawisze mogą mieć **tę samą** małą odchyłkę. To różnica zegarów syntezatora i H1n (50 ppm to 0,09 centa), nie błąd. Odejmij ją i zapisz jako stałą kalibracji.
- W 1A inharmoniczność B ma wyjść praktycznie zero. Program musi to znosić.
- W 1C bas może być lekko niżej, a wiolin wyżej, gładko od środka na zewnątrz.
- W 1B mały głośnik może nie oddać basu. To wada głośnika, nie programu.

**Gotowe, gdy [prop]:**

- 1A: po odjęciu stałej 95% klawiszy w ±0,3 centa, żadnej pomyłki o oktawę
- 1B różni się od 1A najwyżej o 0,5 centa od C2 do C7
- 1C: włączenie stretch tuning widać w wyniku

Jeśli 1A nie przechodzi, błąd jest w programie. Nie idź dalej.

### 12.3 Faza 2. Nastrojone pianino: test pomiaru

To pierwszy test na strunach. **Nastrojone pianino nie wyjdzie na zero** względem równej temperacji: bas będzie niżej, wiolin wyżej. Oceniaj gładkość krzywej, nie odległość od zera.

1. Wybierz pianino strojone niedawno, najlepiej w ostatnich tygodniach. Zapisz datę strojenia.
2. Nagraj zestaw krótki dwa razy, między nagraniami zdejmij i ustaw H1n od nowa. To powtarzalność.
3. Nagraj zestaw pełny.
4. Jeśli właściciel się zgodzi i masz kliny, nagraj 3–4 klawisze ze środka jako pojedyncze struny.

**Gotowe, gdy [prop]:**

- trzy uderzenia tego samego klawisza w ±0,5 centa od C2 do C7
- to samo po ponownym ustawieniu mikrofonu: ±1 cent
- odchyłki układają się w gładką krzywą; typowy klawisz odstaje od niej o mniej niż 2 centy
- rozjazd chóru w środku skali zwykle poniżej 2 centów
- co najmniej 80 z 88 klawiszy z pewnym odczytem

**Wynik zostaje na stałe:** nagrania z fazy 1 i 2 to testy regresji. Każda zmiana DSP musi dać na nich ten sam albo lepszy wynik.

### 12.4 Faza 3. Moje pianino: diagnoza

Bez ruszania kołków. Program ma opisać stan, a Ty sprawdzasz uchem, czy się zgadza.

1. Obejrzyj wnętrze: rdza, brakujące struny, pęknięcia, luźne kołki. Zrób zdjęcia i spisz mapę strun (1, 2 lub 3 na klawisz).
2. Przed uruchomieniem programu wskaż uchem 5 najgorszych klawiszy i zapisz je.
3. Nagraj zestaw pełny dwa razy, tego samego dnia.
4. Porównaj z fazą 2: krzywa, rozjazd chórów, liczba partiali.

**Gotowe, gdy [prop]:**

- mediana różnicy między dwoma nagraniami ≤ 1 centa
- co najmniej 4 z 5 klawiszy wskazanych uchem są wśród najgorszych według programu
- powstaje raport run 0: procent rozstrojenia każdego klawisza i lista podejrzanych strun

**Stop i telefon do stroiciela,** jeśli całość jest niżej o ok. pół tonu, struny są mocno skorodowane albo kołki nie trzymają.

### Bramka po fazie 3: czy H1n wystarcza?

| Co widzisz | Prawdopodobna przyczyna | Co zrobić |
|---|---|---|
| Błędy już w 1A | program | poprawić kod, nic nie kupować |
| 1A dobrze, 1B źle | głośnik, pokój, ustawienia H1n | sprawdzić LO CUT, przesunąć mikrofon |
| Brak odczytu tylko A0–C1 | mało basu, przydźwięk | bliżej strun basowych, potem UMIK-1 |
| Brak odczytu tylko powyżej F♯7 | krótkie wybrzmienie | krótsze okno, mocniejsze uderzenie |
| Skacze środek skali | rozjechane chóry | kliny, nie mikrofon |
| Zakłóca hałas otoczenia | mikrofon słyszy pokój | przetwornik przy strunie (faza 6) |
| Wszystko w progach | – | zostać przy H1n |

### 12.5 Faza 4. Pomiar na żywo

- H1n podłączony przez USB jako interfejs audio, 48 kHz.
- Wodospad, mapa klawiszy, igła, prowadzenie po klawiszach, zapis runów.

**Gotowe, gdy:** wynik na żywo zgadza się z analizą pliku WAV z tego samego uderzenia w ±0,3 centa, jest co najmniej 30 fps i 10 minut bez zgubionych próbek.

### 12.6 Faza 5. Pierwsze strojenie

**Zakup:** klucz z gwiazdką dobraną do kołków, kliny gumowe, taśma filcowa, szczypce Pappsa, okulary ochronne. Najpierw zmierz kołek suwmiarką.

1. Jedna struna ze środka skali, potem jeden chór, potem oktawa F3–F4.
2. Karty akcji, krzywa docelowa i strażnik złego kołka muszą działać przed pierwszym obrotem klucza.
3. Pomiar od razu, po godzinie i następnego dnia: widać, czy kołki trzymają.

**Gotowe, gdy:** oktawa F3–F4 ma unisony ≤ 1 centa i następnego dnia nie uciekła o więcej niż 2 centy **[prop]**. Dopiero potem całe pianino.

### 12.7 Faza 6. Setup profesjonalny

Kupuj krokami. Każdy zakup musi pobić H1n na tych samych nagraniach z faz 1–3.

| Krok | Sprzęt | Koszt | Kiedy ma sens |
|---|---|---|---|
| 6a, opcja | miniDSP UMIK-1 | ok. 480–580 zł | bramka wskazała braki w basie; na szum raczej nie pomoże (własny ok. 29 dB(A)) |
| 6b | jeden przetwornik gitarowy + prosty interfejs USB | interfejs ok. 135–160 zł, przetwornik od kilkudziesięciu zł | hałas otoczenia, pomiar jednej struny |
| 6c | trzy przetworniki + interfejs 4-wejściowy (np. UMC404HD) | interfejs ok. 425–590 zł | wskazywanie struny bez klinów |
| 6d | klucz Jahn 36 cm z wymiennymi końcówkami | ok. 1200 zł | stroisz regularnie |

**Gotowe, gdy:** program sam wskazuje, którą strunę chóru ruszyć, bez klinów.

### 12.8 Etapy kodu a fazy

**Faza** to praca z dźwiękiem i instrumentem, **etap** to praca nad programem. Kroki etapów 1–4: `docs/ROADMAP.md`.

| Etap | Zakres | Gotowe, gdy | Potrzebny w fazie |
|---|---|---|---|
| 1. Rdzeń | `core`, `synth`, `cli analyze`, CI | p95 < 0,3 centa na 88 klawiszach syntetycznych; zgodność z `pianito` ±0,5 centa na własnych WAV | 0–2 |
| 2. Oczy | Apka: widmo, wodospad, mapa klawiszy, igła | p95 klatki < 33 ms na Surface; 10 minut bez xrunów | 4 |
| 3. Diagnoza | Prowadzone 88 klawiszy, B, procenty, raport, SQLite | Dwa kolejne runy różnią się medianą ≤ 1 centa | 3 (raport), 4 (prowadzenie i zapis runów) |
| 4. Strojenie | Krzywa docelowa, karta akcji, kliny, zoom chóru, strażnik złego kołka | Oktawa F3–F4 nastrojona: unisony ≤ 1 centa, potwierdzone nowym runem | 5 |
| 5. Runy | Porównania, przejście zgrubne z nauką opadania, Grafana | Widać dryf każdej struny między runami | po 5 |
| 6. Sprzęt | Osobny kanał na strunę | Apka sama wskazuje strunę w chórze bez klinów | 6 |
| 7. Dodatki | Temperacje, wersja web lub Android, ESP32 | według potrzeb | – |

### 12.9 Co dalej

Porównywanie runów i dryfu, przejście zgrubne z nauką opadania, Grafana, temperacje historyczne, ESP32 z czujnikiem wilgotności. Szczegóły w rozdziałach 3 i 7.

## 13. Ryzyka i otwarte decyzje

- **Symulacja to nie pianino.** Od fazy 1 każda zmiana DSP musi przejść też na nagraniach z faz 1 i 2.
- **Ulepszenia dźwięku w Windows** (redukcja szumów, skupienie na głosie) zniekształcają wybrzmienie. Wyłącz je w ustawieniach dźwięku. Trybu RAW `cpal` nie ma, ale apka wykrywa takie mikrofony testem z głośnikiem i kamertonem ([ADR 0012](adr/0012-test-mikrofonu.md)).
- **Surface.** Nie wiadomo, czy to Pro 4 (2015), czy Laptop 4 (2021). Na słabszym kompilacja będzie uciążliwa, uruchamianie nie.
- **Licencja.** `pianito` jest na MIT, więc wolno z niego czerpać z podaniem źródła. Entropy Piano Tuner jest na GPL-3: pomysły tak, kod tylko, gdy muzykant też będzie na GPL.
- **Nazwa.** `muzykant` i `muzykant-core` są wolne na crates.io (sprawdzone 2026-12-27).
- Pierwsze ADR-y do spisania: 0001 natywna apka zamiast web, 0002 egui, 0003 SQLite i surowe WAV, 0004 definicja procentu rozstrojenia.
- Rozstrzygnięte: repo na licencji MIT, nagłówki commitów po angielsku, na start pianino (fortepian przez edytowalną mapę strun). Kolejność prac: rozdział 12, kroki w kodzie: `docs/ROADMAP.md`.

## 14. Źródła

Akustyka i strojenie

- Rigaud, David, Daudet, *A parametric model and estimation techniques for the inharmonicity and tuning of the piano*, JASA 133(5), 2013: <https://hal-imt.archives-ouvertes.fr/hal-00856735>
- Rigaud, David, *Piano sound analysis using NMF with inharmonicity constraint*, EUSIPCO 2012 (zakres B): <https://new.eurasip.org/Proceedings/Eusipco/Eusipco2012/Conference/papers/1569585169.pdf>
- Hinrichsen, *Entropy-based tuning of musical instruments* (inne podejście do krzywej): <https://arxiv.org/abs/1203.5101>
- J. Page, zapas przy podnoszeniu stroju: <https://mmdigest.com/Archives/Digests/200203/2002.03.31.09.html>
- Dyskusja o zmierzonym opadaniu: <https://forum.pianoworld.com/ubbthreads.php/topics/2755047/re-using-easy-piano-tuner.html>
- Instrukcja TuneLab, strojenie po szczytach widma: <https://www.scribd.com/doc/274599186/TuneLab-Android-Manual>
- M. Cerisano, *Unison Drift*, PTJ 2016: <https://www.scribd.com/document/728465945/PTJ-Unison-Drift-For-Public>
- Czujniki magnetyczne, dyskusja PTG: <https://my.ptg.org/discussion/use-of-magnetic-sensors-for-piano-tuning-a-scorecard>
- Patent US 6479738: <https://patents.google.com/patent/US6479738>

Kod i narzędzia

- `pianito` i raport z testu na pianinie: <https://github.com/4esv/pianito>
- egui, lista zmian (0.34 API, 0.35 `egui_mcp`): <https://github.com/emilk/egui/blob/main/CHANGELOG.md>
- `cpal`: <https://github.com/RustAudio/cpal>, `wasapi`: <https://crates.io/crates/wasapi>
- WSLg, dźwięk przez RDP: <https://github.com/microsoft/wslg>
- Sieć w WSL 2: <https://learn.microsoft.com/en-us/windows/wsl/networking>
- Chrome a sprzętowa redukcja szumów: <https://developer.chrome.com/blog/disabling-hardware-noise-suppression>
- `grafana/otel-lgtm`: <https://github.com/grafana/docker-otel-lgtm>
- AGENTS.md w Claude Code: <https://code.claude.com/docs/en/memory>

Próbki: Salamander Grand Piano <https://github.com/sfzinstruments/SalamanderGrandPiano>, Iowa MIS <https://theremin.music.uiowa.edu/MISpiano.html>

Ceny: UMIK-1 (Allegro, poweraudio.pl), UMC404HD (muziker.pl, taurustechstage.pl), zestaw stroikowy (thomann.pl), kliny (pianorenovation.pl).
