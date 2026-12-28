# muzykant

<!-- Baner tymczasowy. -->
![muzykant: góral stroi pianino na tle Tatr](image.png)

Stroik do pianina w Ruście. Mierzy 88 klawiszy, liczy krzywą docelową dla konkretnego instrumentu i mówi, którą strunę i o ile naciągnąć. Docelowo natywna apka na Windows w jednym pliku `.exe`.

![Szkic interfejsu: widmo i wodospad nad mapą klawiszy, karta akcji, igła i chór strun](docs/ui-szkic.png)

*Zrzut z prototypu, na danych syntetycznych.*

> **Status: początek prac.** Stroika do użycia na instrumencie jeszcze nie ma. Działa pomiar nagrań WAV z wiersza poleceń i okno miernika: widmo, wodospad, igła i zbliżenie na struny. Całość sprawdzona na dźwiękach syntetycznych, ale nie na prawdziwym pianinie.

## Dlaczego nie zwykły stroik

- **Struny są sztywne.** Ich składowe leżą wyżej niż wielokrotności podstawy, więc muzykant dopasowuje do każdego klawisza częstotliwość i inharmoniczność: `f_n = n·F0·sqrt(1 + B·n²)`.
- **Równa temperacja to zły cel.** Bas stroi się niżej, a wiolin wyżej, zależnie od egzemplarza. Na skrajach skali różnica sięga kilkunastu do kilkudziesięciu centów.
- **Klawisz to zwykle dwie lub trzy struny.** Jeden mikrofon nie wskaże, która z otwartych strun jest zła, dlatego apka poprowadzi pracę z klinami, struna po strunie.

## Jak ma działać

1. **Diagnoza:** przejście przez 88 klawiszy, odchyłki, rozjazd strun i inharmoniczność.
2. **Plan:** krzywa docelowa dla tego instrumentu i kolejność pracy.
3. **Strojenie:** karta akcji („a¹, struna środkowa, naciągnij o 6,4 centa”), igła i zoom na chór strun.
4. **Weryfikacja:** nowy pomiar i porównanie z poprzednimi.

Cel dokładności: p95 błędu poniżej 0,3 centa na dźwiękach syntetycznych przy SNR 20 dB.

## Co jest w repo

| Plik | Zawartość |
|---|---|
| [`docs/KNOWLEDGE.md`](docs/KNOWLEDGE.md) | Teoria, algorytmy, architektura, sprzęt, etapy i źródła |
| [`docs/ROADMAP.md`](docs/ROADMAP.md) | Plan implementacji etapów 1–4 |
| [`AGENTS.md`](AGENTS.md) | Zasady pracy z kodem, testy, commity |
| `crates/` | Kod: pomiar (`core`), syntezator testowy (`synth`), zapis (`store`), wiersz poleceń (`cli`), okno (`app`) |
| `lab/ui-prototype/` | Prototyp interfejsu w `egui` z wbudowanym syntezatorem |
| `lab/physics.py` | Inharmoniczność, krzywa docelowa, obrót kołka, dudnienia |
| `lab/sim.py` | Dokładność pomiaru jednej struny w szumie |
| `lab/unison.py` | Kiedy w widmie widać osobne struny chóru |
| `cog.toml` | Reguły commitów dla cocogitto |

Układ i polecenia w `AGENTS.md` opisują stan docelowy; części z nich jeszcze nie ma.

## Uruchomienie

### Pomiar nagrania

Potrzebny Rust z `rustup`; wersję wskazuje `rust-toolchain.toml`.

```bash
cargo run --release -p muzykant-cli -- analyze synth --key 49        # dźwięk próbny
cargo run --release -p muzykant-cli -- analyze a4.wav --key 49 --strings 1
cargo run --release -p muzykant-cli -- bench                         # dokładność i czas
```

`--strings` to liczba strun, które brzmią, czyli nie są stłumione klinem.

### Okno miernika

Na Debianie i Ubuntu potrzebne są też `pkg-config` i `libasound2-dev`.

```bash
cargo run -p muzykant-app -- --input synth          # pianino próbne, bez mikrofonu
cargo run -p muzykant-app -- --input a4.wav --key 49
cargo run -p muzykant-app                           # domyślny mikrofon
```

Plik `.exe` dla Windows buduje się w WSL (potrzebny `mingw-w64`):

```bash
rustup target add x86_64-pc-windows-gnu            # raz
cargo build --release --target x86_64-pc-windows-gnu -p muzykant-app
```

Pierwsze budowanie jest ciężkie. Przy 4 GB RAM ogranicz je do dwóch zadań (`CARGO_BUILD_JOBS=2`) i zostaw kilka GB wolnego na C:, bo tam rosną dysk i plik wymiany WSL.

### Symulacje

Potrzebny Python 3 z `numpy` i `scipy`:

```bash
python3 -m venv ~/.venvs/muzykant
~/.venvs/muzykant/bin/pip install numpy scipy

~/.venvs/muzykant/bin/python lab/physics.py   # poniżej sekundy
~/.venvs/muzykant/bin/python lab/unison.py    # ok. 30 s
~/.venvs/muzykant/bin/python lab/sim.py       # ok. 10 minut
```

### Prototyp interfejsu

Potrzebny Rust 1.95 lub nowszy, a na Debianie i Ubuntu także `pkg-config` i `libasound2-dev`.

```bash
cd lab/ui-prototype && cargo run --release
```

Prototyp odgrywa krótką sekwencję syntetycznych dźwięków i zatrzymuje obraz. Opcja `--mic` tylko otwiera mikrofon; dźwięk z niego nie jest analizowany.

## Plan

| Etap | Zakres |
|---|---|
| 0. Sonda | Nagrania testowe i wybór mikrofonu |
| 1. Rdzeń | Pomiar, syntezator testowy, CLI, CI |
| 2. Oczy | Widmo, wodospad, mapa klawiszy, igła |
| 3. Diagnoza | Prowadzone 88 klawiszy, raport, SQLite |
| 4. Strojenie | Krzywa docelowa, karta akcji, zoom chóru, strażnik złego kołka |
| 5. Runy | Porównania, przejście zgrubne, Grafana |
| 6. Sprzęt | Lepszy mikrofon, przetworniki przy strunach |
| 7. Dodatki | Temperacje historyczne, wersja web lub Android, czujnik klimatu |

Kryteria ukończenia etapów są w [rozdziale 12 bazy wiedzy](docs/KNOWLEDGE.md#12-etapy). Podział na kroki: [`docs/ROADMAP.md`](docs/ROADMAP.md).

## Bezpieczeństwo

Struny pianina są pod dużym naciągiem i mogą pęknąć. Zakładaj okulary ochronne. Jeśli wysokość nie zmienia się mimo kręcenia, przestań: to może być zły kołek. Instrument niższy o ok. pół tonu lub z rdzą na strunach niech najpierw obejrzy stroiciel.

## Współpraca

Przed zmianami przeczytaj [`AGENTS.md`](AGENTS.md), a przed zmianą w pomiarze, krzywej lub akcjach także rozdziały 3, 4 i 6 [`docs/KNOWLEDGE.md`](docs/KNOWLEDGE.md). Commity według [Conventional Commits](https://www.conventionalcommits.org/pl/v1.0.0/).

## Licencja

[MIT](LICENSE)
