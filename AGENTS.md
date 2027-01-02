# AGENTS.md: muzykant

Stroik do pianina w Ruście. Mierzy 88 klawiszy, liczy krzywą docelową dla konkretnego instrumentu i mówi, którą strunę i o ile naciągnąć. Natywna apka na Windows (egui). Docker i WSL służą do budowania, testów i Grafany.

Teoria, algorytmy, sprzęt i uzasadnienia: `docs/KNOWLEDGE.md`. **Przed zmianą w DSP, krzywej docelowej lub akcjach przeczytaj rozdziały 3, 4 i 6.** Kolejność prac: rozdział 12.

Status: projekt startuje. Jeśli opisanej części jeszcze nie ma, utwórz ją zgodnie z tą strukturą.

## Mapa repo

| Ścieżka | Odpowiada za | Nie wolno |
|---|---|---|
| `crates/muzykant-core` | DSP, inharmoniczność, krzywa, akcje | używać I/O, zegara systemowego, wątków, egui, cpal |
| `crates/muzykant-synth` | dźwięki testowe o znanej prawdzie | zależeć od `core` (ma być niezależnym sprawdzianem) |
| `crates/muzykant-store` | SQLite, migracje, WAV | liczyć centy |
| `crates/muzykant-app` | GUI, audio, wątki | zawierać logiki pomiaru |
| `crates/muzykant-cli` | `analyze`, `replay`, `report`, `bench` | – |
| `lab/` | prototypy w Pythonie | trafiać do wydania |
| `tools/` | wersja, licencje, ikona, opis plików Windows | – |
| `docs/adr/` | decyzje architektoniczne | – |

## Polecenia

```bash
cargo run -p muzykant-app -- --input synth          # bez mikrofonu
cargo run -p muzykant-app -- --input plik.wav
cargo run -p muzykant-cli -- analyze plik.wav --key 49

cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo test -p muzykant-core --test accuracy --release   # bramka dokładności
cargo deny check                                        # podatności, licencje, źródła paczek

cargo build --release --target x86_64-pc-windows-gnu -p muzykant-app   # .exe z WSL
docker compose up -d                                 # Grafana na :3000
```

Podgląd działającej apki przez MCP (`egui_mcp`): `EGUI_INSPECTION=1 cargo run -p muzykant-app --features eframe/inspection -- --input synth`

## Twarde reguły

**Pomiar**

1. Partiale nie są wielokrotnościami podstawy. Zawsze `f_n = n·F0·sqrt(1 + B·n²)`. Nie używaj YIN, autokorelacji ani grzebienia `n·f0` jako wyniku końcowego.
2. Celem jest `TargetCurve`, nigdy czyste `440·2^(n/12)`.
3. Odczyt bez wystarczającej pewności nie trafia do bazy. Nigdy nie zapisuj `0.0` jako zastępnika braku danych.
4. Jeden mikrofon i kilka otwartych strun nie wskazują, która struna jest zła. Nie generuj takiej akcji bez klinów, wykrytego ruchu szczytu lub osobnego kanału na strunę.
5. Szukaj w ±200 centów od oczekiwanego klawisza i sprawdzaj pomyłkę o oktawę.

**Typy i jednostki**

6. Klawisz to `KeyIndex` 1–88 (A4 = 49), struna to `StringIndex` od lewej. Nazwy dźwięków powstają tylko w UI. Polskie H to angielskie B, a polskie B to A♯.
7. Częstotliwość, fazę i czas licz w `f64`; bufory próbek w `f32`. W bazie Hz, nie centy.
8. Każdy pomiar ma `dsp_version`. Zmiana wyniku na tych samych danych = podbicie wersji.

**Czas rzeczywisty**

9. W wątku audio zero alokacji, blokad, logów i I/O. Tylko kopia do bufora kołowego.
10. GUI nie liczy FFT i nie czyta bazy w klatce. Budżet klatki: 16 ms, twardy limit 33 ms.

**Bezpieczeństwo użytkownika**

11. Nie osłabiaj strażnika złego kołka ani limitów podciągania. Zmiana progów wymaga ADR i testu.

**Kod**

12. Nowa funkcja musi działać z `--input synth` i `--input plik.wav`.
13. Bez `unwrap()` i `panic!` poza testami. Błędy: `thiserror` w bibliotekach, `anyhow` w binarkach.
14. Nie kopiuj kodu z projektów GPL (np. Entropy Piano Tuner). Kod z `pianito` (MIT) tylko z podaniem źródła.

## egui: pułapka na stare przykłady

Używamy `eframe`/`egui` 0.38. Aplikacja implementuje `App::ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame)`; `App::update` już nie istnieje. Zamiast `SidePanel` i `TopBottomPanel` jest `Panel`. Nie zgaduj API z pamięci, sprawdź docs.rs dla przypiętej wersji. Kolory i odstępy bierz z `theme.rs`, bez wartości wpisanych w widokach.

## Testy

- `accuracy`: 88 klawiszy z `muzykant-synth`, losowe B, odstrojenie i szum. p95 błędu < 0,3 centa przy SNR 20 dB. Nie podnoś progu, żeby test przeszedł.
- Przypadki z rozdziału 4.3 bazy wiedzy (oktawa niżej, pianino niższe o półton, wybrzmienie, poprzedni klawisz w tle, chór rozjechany o 20 centów) mają własne testy regresji.
- UI: zrzuty przez `egui_kittest`, stan ustalony, bez zegara.
- Błąd znaleziony na prawdziwym pianinie najpierw staje się testem (nagranie lub parametry syntezy), potem poprawką.

## Gotowe, gdy

- przechodzą fmt, clippy, nextest i `accuracy`
- zmiana w UI ma zrzut, zmiana w DSP ma liczby przed i po
- decyzja architektoniczna ma ADR w `docs/adr/NNNN-tytul.md` (kontekst, decyzja, odrzucone opcje, skutki)
- `docs/KNOWLEDGE.md` zgadza się z kodem

## Commity i wersje

[Conventional Commits 1.0.0](https://www.conventionalcommits.org/pl/v1.0.0/) i SemVer. Numer wersji wynika z historii commitów, więc typ ma znaczenie.

```text
fix(core): reject octave-below readings in guided mode

The octave-below key shares the even partials of the target,
so the comb score alone cannot tell them apart.
p95 error at 20 dB SNR: 0.24 c -> 0.21 c

DSP-Version: 4
Closes: #31
```

| Typ | Kiedy | Podbija w 0.x | Podbija od 1.0 |
|---|---|---|---|
| `feat` | nowa możliwość dla użytkownika | minor | minor |
| `fix` | poprawka błędu | patch | patch |
| `perf` | szybciej, te same wyniki | patch | patch |
| `revert` | cofnięcie commita, stopka `Refs: <sha>` | patch | patch |
| `refactor`, `test`, `docs`, `style`, `build`, `ci`, `chore` | użytkownik nie widzi różnicy | – | – |
| dowolny z `!` i stopką `BREAKING-CHANGE: <opis>` | zmiana niezgodna | minor | major |

- **Zakres** to crate bez przedrostka: `core`, `synth`, `store`, `app`, `cli`, a poza tym `lab` i `deps`. Gdy żaden nie dominuje, pomiń zakres.
- **Nagłówek** po angielsku, tryb rozkazujący, mała litera, bez kropki, do 72 znaków. Treść mówi, dlaczego.
- **Stopki** zawsze jako `Klucz: wartość`, w kluczu łącznik zamiast spacji (`Closes: #31`, `BREAKING-CHANGE: …`). Inaczej git nie odczyta `DSP-Version`.
- **Jeden commit to jedna zmiana** razem z jej testami. Nie mieszaj `refactor` z `fix` ani `feat`.
- **Niezgodna** jest zmiana, po której starsza wersja nie otworzy bazy lub profilu instrumentu, albo inaczej działa flaga CLI lub format eksportu. API między crate'ami się nie liczy.
- **Zmiana wyników pomiaru** na tych samych danych to `fix` lub `feat`, nigdy `refactor` ani `perf`. Wymaga stopki `DSP-Version: <nowy numer>` i p95 przed i po w treści.
- **PR scalamy przez squash**: tytuł PR ma format nagłówka, opis PR niesie treść i stopki.
- **Jedna wersja** na cały workspace, w `Cargo.toml`, tagi `vX.Y.Z`. Liczy ją `tools/version.py`. Scalenie do `main` z `feat` lub zmianą niezgodną samo wypuszcza wydanie: workflow `Release` wpisuje numer, robi tag i publikuje (ADR 0013). Nie zmieniaj numeru ręcznie. Same poprawki czekają na następne wydanie albo na ręczne uruchomienie `Release`. `v1.0.0` dopiero, gdy faza 5 (pierwsze strojenie) przejdzie na prawdziwym pianinie.
- Typ, zakres i składnię sprawdza `cog` (cocogitto, konfiguracja w `cog.toml`): hook `commit-msg` lokalnie, `cog verify` na tytule PR w CI. Długość, język i stopkę `DSP-Version` sprawdza autor.

```bash
cog install-hook --all          # raz po sklonowaniu
python3 tools/version.py next   # jaka będzie następna wersja
python3 tools/version.py notes  # opis następnego wydania
```

Repo używa formatu obiektów SHA-256, a `cog` 7.0 go nie obsługuje. Dlatego `cog install-hook`, `cog check` i `cog bump` kończą się błędem, a działa tylko `cog verify`. Hook zakładamy ręcznie:

```bash
printf '#!/bin/sh\ncog verify --file "$1"\n' > .git/hooks/commit-msg && chmod +x .git/hooks/commit-msg
```

## Styl

Kod i nazwy po angielsku. Dokumentacja i UI po polsku; teksty UI w jednym pliku tłumaczeń. Małe PR-y: jeden cel, jeden etap.

## Nie rób bez pytania

- nowe zależności z licencją inną niż MIT, Apache-2.0, BSD, ISC lub Zlib
- zmiana schematu bazy bez migracji
- aktualizacja `egui` lub `wgpu` przy okazji innego zadania
- dodawanie nagrań WAV do repo (najpierw rozmiar i miejsce)
- tagi, ręczne uruchomienie `Release` i przepisywanie historii `main`
