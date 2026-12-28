# Plan implementacji (kod)

Stan na 2026-12-27. Zakres autopilota: etapy 1–4. Kryteria etapów pochodzą z rozdziału 12 [bazy wiedzy](KNOWLEDGE.md), zasady z [`AGENTS.md`](../AGENTS.md). Fazy pracy z instrumentem i sprzętem są tylko tam. Ten plik mówi, w jakiej kolejności i po czym poznać, że krok jest skończony.

## Ustalenia

| Temat | Decyzja |
|---|---|
| Zakres | Etapy 1–4. Etapy 5–7 po fazach 2 i 3, czyli testach na prawdziwych pianinach |
| Git | Jedna gałąź na etap, małe commity, push gałęzi. Scala właściciel repo. Bez tagów, wydań i przepisywania historii `main` |
| Budowanie | Rust lokalnie w WSL, `.exe` kompilowany skrośnie. Docker nie jest potrzebny do etapów 1–4 |
| Nagrania | Później. Do tego czasu wyniki dotyczą tylko syntezy |
| Instrument | Domyślnie pianino. Mapa strun jest edytowalna, więc fortepian nie wymaga zmian w kodzie |

Gałęzie idą jedna z drugiej: `feat/stage-1-core`, `feat/stage-2-app` itd. Nie czekam na scalenie poprzedniej. Po scaleniu przez squash włączam `main` do następnej gałęzi zwykłym merge, bez force push.

## Przygotowanie

1. Pakiety systemowe (właściciel repo, wymaga hasła):

   ```bash
   sudo apt install -y build-essential pkg-config libasound2-dev mingw-w64 \
     mesa-vulkan-drivers libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxi6 libxrandr2
   ```

2. Rust przez `rustup`, przypięty w `rust-toolchain.toml`; cel `x86_64-pc-windows-gnu`; `cargo-nextest`, `cocogitto`, `cargo-deny`.
3. WSL ma 3,6 GB RAM, więc budowanie zaczyna od 4 zadań naraz. Jeśli zabraknie pamięci, mniej zadań albo więcej pamięci w `.wslconfig`.

## Etap 1. Rdzeń

Gałąź `feat/stage-1-core`. Najwięcej ryzyka, więc idzie pierwszy.

| Krok | Zakres | Gotowe, gdy |
|---|---|---|
| 1.1 | Workspace z `lab/` poza nim, lints, `deny.toml`, CI, ADR 0001–0004 z rozdziału 13 | fmt, clippy i testy przechodzą na pustych crate'ach |
| 1.2 | `synth`: struna (F0, B, zanik), chór, szum o zadanym SNR, przydźwięk 50 Hz, mikrofon bez dołu, poprzedni klawisz w tle; stałe ziarno | Częstotliwości partiali zgadzają się ze wzorem, bez użycia `core` |
| 1.3 | `core`: `KeyIndex`, `StringIndex`, `Hz`, `Cents`, mapa strun, model B | Testy własności: konwersje w obie strony, granice 1–88 |
| 1.4 | Pomiar jednej struny: zgrubna siatka (odchyłka × B), interpolacja szczytów, odporne dopasowanie (F0, B) według 4.1–4.2 | `accuracy`: p95 < 0,3 centa na 88 klawiszach przy SNR 20 dB |
| 1.5 | Pewność odczytu, odrzucanie, kontrola oktawy; brak odczytu jako osobny typ, nigdy `0.0` | Oktawa niżej, pianino niższe o półton, wybrzmienie i klawisz w tle mają testy regresji |
| 1.6 | Zoom na partial: liczba strun i `spread` | Chór rozjechany o 20 centów daje osobne szczyty; zlany chór jest zgłaszany jako nierozdzielony |
| 1.7 | Strumień: automat stanów uderzenia, ten sam wynik dla różnych podziałów na bufory | Test własności na losowych rozmiarach bloków |
| 1.8 | `cli`: `analyze` (tekst i JSON), `bench` | Działa z syntezy i z WAV, także 44,1 kHz i stereo |

## Etap 2. Oczy

Gałąź `feat/stage-2-app`.

| Krok | Zakres | Gotowe, gdy |
|---|---|---|
| 2.1 | Szkielet `app`: `theme.rs`, plik tłumaczeń, nazwy dźwięków H/B, pusty ekran | Test nazw 88 klawiszy; H₁ to klawisz 15 (B1) |
| 2.2 | Wejścia za jednym interfejsem: synteza, WAV, mikrofon przez `cpal`; bufor `rtrb`; licznik xrunów | Wątek audio bez alokacji, potwierdzone testem z liczącym alokatorem |
| 2.3 | Wątek DSP: widmo i zdarzenia pomiaru do GUI | GUI nie liczy FFT; zgubione wiersze nie blokują DSP |
| 2.4 | Widmo, wodospad na teksturze kołowej, mapa klawiszy | Zrzuty `egui_kittest`; partial trafia w kolumnę swojego klawisza |
| 2.5 | Igła, stroboskop, zoom ±50 centów, przezroczystość jako pewność | Zrzuty: za nisko, w tolerancji, za wysoko, brak odczytu |
| 2.6 | Wybór urządzenia, komunikaty o braku mikrofonu, `.exe` | `.exe` się buduje; pomiar czasu klatki w apce |

Prototyp z `lab/ui-prototype` jest wzorem wyglądu, nie źródłem kodu: liczy FFT w wątku GUI i ma kolory wpisane w widoku.

## Etap 3. Diagnoza

Gałąź `feat/stage-3-diagnosis`.

| Krok | Zakres | Gotowe, gdy |
|---|---|---|
| 3.1 | `store`: schemat z rozdziału 8, migracje, surowe WAV; w bazie Hz | Migracje od zera i z każdej poprzedniej wersji |
| 3.2 | Sesja: 88 klawiszy, cofanie, pomijanie, autozapis po klawiszu, wznowienie | Przerwanie procesu w środku runu nie gubi zapisanych klawiszy |
| 3.3 | Krzywa docelowa według 3.3: wygładzone B osobno dla strun owijanych i gładkich, braki uzupełnione | Zgodność z `lab/physics.py`; kształt Railsbacka; działa mimo brakujących klawiszy |
| 3.4 | `offset`, `spread`, procent rozstrojenia, wynik instrumentu, podejrzane struny | Testy na instrumencie syntetycznym o znanym rozstrojeniu |
| 3.5 | Ekrany: profil instrumentu, prowadzenie, podsumowanie; `cli replay` i `report` | Cały run przechodzi z `--input synth`; dwa runy różnią się medianą ≤ 1 centa |

Krzywa jest tu, a nie w etapie 4, bo bez niej nie da się policzyć odchyłki, a cel `440·2^(n/12)` jest zabroniony.

## Etap 4. Strojenie

Gałąź `feat/stage-4-tuning`.

| Krok | Zakres | Gotowe, gdy |
|---|---|---|
| 4.1 | Akcje: struktura z rozdziału 6, kolejność klawiszy i strun, kliny | Bez klinów lub ruchu szczytu akcja nie wskazuje struny |
| 4.2 | Strażnik złego kołka i limity, ADR 0005 z progami | Testy: brak reakcji, ruch w złą stronę, ruch innej struny, wysokość ponad celem |
| 4.3 | Wykrywanie, która struna się rusza, po przesunięciu szczytu | Poprawnie w syntezie; przy niejednoznaczności brak wskazania |
| 4.4 | Karta akcji, zoom chóru, lista startowa z okularami, ostrzeżenie o niskim stroju lub rdzy, tryb bez rąk | Zrzuty; karta czytelna z 1,5 m |
| 4.5 | Symulowany stroiciel wykonuje polecenia z błędem ręki | Oktawa F3–F4: unisony ≤ 1 centa, potwierdzone nowym runem |

**Strażnik nie widzi klucza.** Wie tylko, że akcja trwa i że kolejne odczyty się nie zmieniają. Jeśli po zmianie kołka nie ma pewnego odczytu, apka każe przerwać i uderzyć klawisz, a nie zakłada, że jest dobrze. Progi startowe będą ostrożne.

Gdy instrument wymaga przejścia zgrubnego, apka o tym mówi i nie prowadzi strojenia dokładnego. Samo przejście z zapasem to etap 5.

## Czego autopilot nie potwierdzi

| Kryterium | Czego brakuje |
|---|---|
| Zgodność z `pianito` ±0,5 centa na własnych WAV | Nagrań |
| p95 klatki < 33 ms i 10 minut bez xrunów | Uruchomienia na Surface |
| Powtarzalność runów na instrumencie | Pianina |
| Nastrojona oktawa F3–F4 | Pianina, klinów i klucza |

Te punkty zostają oznaczone jako niesprawdzone. Jak nagrywać: protokół w 12.1 bazy wiedzy.

## Praca bez nadzoru

Każdy krok: test, kod, pełny zestaw sprawdzeń z `AGENTS.md`, commit, push. Na koniec etapu: aktualizacja README i bazy wiedzy, treść PR z liczbami i zrzutami.

Zatrzymuję się i pytam, gdy:

- bramka 0,3 centa nie przechodzi mimo prób; progu nie podnoszę
- potrzebna jest zależność z licencją spoza listy
- decyzja osłabiałaby strażnika lub limity
- trzeba coś usunąć albo zmienić poza repo

Resztę rozstrzygam sam i zapisuję w ADR lub w treści commita.

## Później

Fazy 0–3 z rozdziału 12 bazy wiedzy, potem etapy 5–7. Kolejność może się zmienić po pierwszych nagraniach.
