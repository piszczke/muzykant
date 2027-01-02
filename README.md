# muzykant

<!-- Baner tymczasowy. -->
![muzykant: góral stroi pianino na tle Tatr](image.png)

Stroik do pianina w Ruście. Mierzy 88 klawiszy, liczy krzywą docelową dla konkretnego instrumentu i mówi, którą strunę i o ile naciągnąć. Docelowo natywna apka na Windows w jednym pliku `.exe`.

![Okno muzykanta: widmo i wodospad nad mapą klawiszy, werdykt „Stroi”, igła, zbliżenie na struny i pięciolinia](docs/v0.1.0.png)

*Miernik na Windows. Gra wbudowane pianino próbne, czyli dźwięk syntetyczny.*

> **Status: początek prac.** Stroika do użycia na instrumencie jeszcze nie ma. Działa pomiar nagrań WAV z wiersza poleceń i okno: miernik (widmo, wodospad, igła, zbliżenie na struny) diagnoza całego pianina z zapisem do bazy oraz strojenie struna po strunie ze strażnikiem złego kołka. Całość sprawdzona na dźwiękach syntetycznych, ale nie na prawdziwym pianinie.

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
| [`docs/KNOWLEDGE.md`](docs/KNOWLEDGE.md) | Teoria, algorytmy, architektura, sprzęt, fazy testów i źródła |
| [`docs/ROADMAP.md`](docs/ROADMAP.md) | Plan implementacji etapów 1–4 |
| [`AGENTS.md`](AGENTS.md) | Zasady pracy z kodem, testy, commity |
| `crates/` | Kod: pomiar (`core`), syntezator testowy (`synth`), zapis (`store`), wiersz poleceń (`cli`), okno (`app`) |
| `lab/ui-prototype/` | Prototyp interfejsu w `egui` z wbudowanym syntezatorem |
| `lab/physics.py` | Inharmoniczność, krzywa docelowa, obrót kołka, dudnienia |
| `lab/sim.py` | Dokładność pomiaru jednej struny w szumie |
| `lab/unison.py` | Kiedy w widmie widać osobne struny chóru |
| `cog.toml` | Reguły commitów dla cocogitto |

Układ i polecenia w `AGENTS.md` opisują stan docelowy; części z nich jeszcze nie ma.

## Pobieranie

Gotowe programy dla Windows są w [wydaniach](https://github.com/piszczke/muzykant/releases): `muzykant.exe` (okno) i `muzykant-cli.exe` (wiersz poleceń). Niczego nie trzeba instalować.

Pliki nie mają jeszcze podpisu cyfrowego, więc Windows może pokazać ostrzeżenie „System Windows ochronił ten komputer”. Zanim klikniesz „Więcej informacji” i „Uruchom mimo to”, sprawdź, czy suma pliku zgadza się z `SHA256SUMS.txt` z tego samego wydania:

```powershell
Get-FileHash .\muzykant.exe -Algorithm SHA256
```

Nazwę, wersję i autora pokazuje Eksplorator: prawy przycisk, Właściwości, Szczegóły. Wersja z dopiskiem, na przykład `0.1.0+57db008`, to build próbny, a nie wydanie.

## Uruchomienie

### Pomiar nagrania

Potrzebny Rust z `rustup`; wersję wskazuje `rust-toolchain.toml`.

```bash
cargo run --release -p muzykant-cli -- analyze synth --key 49        # dźwięk próbny
cargo run --release -p muzykant-cli -- analyze a4.wav --key 49 --strings 1
cargo run --release -p muzykant-cli -- analyze zestaw.wav --set full  # 88 klawiszy w jednym pliku
cargo run --release -p muzykant-cli -- bench                         # dokładność i czas
```

Nagranie całego pianina zapiszesz jako run z raportem:

```bash
cargo run --release -p muzykant-cli -- import pianino.wav --db ~/muzykant --piano "Moje pianino"
cargo run --release -p muzykant-cli -- report --db ~/muzykant
```

`--strings` to liczba strun, które brzmią, czyli nie są stłumione klinem.

### Okno miernika

Na Debianie i Ubuntu potrzebne są też `pkg-config` i `libasound2-dev`.

```bash
cargo run -p muzykant-app -- --input synth          # pianino próbne, bez mikrofonu
cargo run -p muzykant-app -- --input a4.wav --key 49
cargo run -p muzykant-app                           # domyślny mikrofon
```

Naukę zacznij od samouczka (klawisz `I`). Nie potrzebujesz pianina ani mikrofonu: pierwszy krok samouczka włącza pianino próbne, które gra samo.

| Klawisz | Działanie |
|---|---|
| `I` | samouczek |
| `S` | ściąga o wybranym klawiszu |
| `Z` | zły odczyt: zapisuje nagranie ostatniego uderzenia z opisem w folderze danych, w `zgloszenia` |
| `M` | jasny motyw do pracy w dzień albo ciemny |
| `F` | siatka częstotliwości na wodospadzie |
| `P` | chowa i pokazuje pięciolinię; wodospad zajmuje jej miejsce |
| strzałki | poprzedni i następny klawisz (poza strojeniem) |
| spacja | potwierdzenie klinów przy strojeniu |
| `D` | włącza i wyłącza sygnały dźwiękowe przy strojeniu |
| `W` | widok z daleka przy strojeniu: samo polecenie i igła na całym ekranie |
| pedał do przewracania stron | przy strojeniu: prawy potwierdza kliny, lewy powtarza sygnał |

Na Windows apką steruje też pad Xbox, więc nie trzeba dotykać komputera ani do niego podchodzić. Połącz go w ustawieniach Bluetooth systemu Windows. Przed strojeniem apka pokazuje, czy go widzi.

| Przycisk | Działanie |
|---|---|
| krzyżak | w lewo i w prawo: klawisz, w górę i w dół: oktawa; w formularzach: następne pole i zmiana liczby |
| A | wybiera, a przy strojeniu potwierdza kliny |
| B | wstecz |
| X | w mierniku zgłasza zły odczyt, przy strojeniu powtarza sygnał, w diagnozie cofa ostatni klawisz |
| Y | ściąga, w diagnozie pomija klawisz, przy strojeniu strunę |
| Menu | otwiera diagnozę, a po niej podsumowanie; przy strojeniu włącza widok z daleka |

Po STOP pad nie pozwala iść dalej: trzeba podejść, sprawdzić kołek i nacisnąć spację ([ADR 0011](docs/adr/0011-pad.md)). Z prawdziwym padem jeszcze tego nie sprawdzono.

Liczbę klawiszy (88, 85, 76, 73, 61, 49 lub własny zakres) wybierasz na górnym pasku, a osobno dla każdego pianina w jego profilu. Kulka na pięciolinii pokazuje dźwięk, który słychać, także gdy to nie jest wybrany klawisz.

Przycisk „Diagnoza” prowadzi przez 88 klawiszy i zapisuje każdy odczyt od razu, więc można przerwać i wrócić. Dane leżą w `%LOCALAPPDATA%\muzykant` (Windows) albo `~/.local/share/muzykant` (Linux); inny folder podasz przez `--db`. Ten sam folder czyta `muzykant-cli report --db`.

Po diagnozie przycisk „Strojenie” pyta, co stroić: całe pianino, oktawę f–f¹ (dobra na pierwszy raz), najgorsze klawisze albo własny zakres. Możesz też pracować z taśmą filcową ([ADR 0008](docs/adr/0008-zakres-strojenia.md)). Potem apka prowadzi struna po strunie: ustaw kliny, uderz, naciągnij lub poluzuj, uderz znowu. Nastrojona struna przechodzi próbę: dwa mocne uderzenia bez dotykania klucza. Po ostatniej strunie wyjmujesz kliny, a apka sprawdza cały klawisz ([ADR 0007](docs/adr/0007-proba-trzymania.md)). Gdy struna nie reaguje albo idzie w złą stronę, apka każe przerwać. Po każdym uderzeniu słychać sygnał, co dalej, więc nie trzeba patrzeć na ekran ([ADR 0009](docs/adr/0009-sygnaly-i-pedal.md)). Na pianinie próbnym kołek obracasz przyciskiem „Próbne: obróć kołek”. **Progi bezpieczeństwa sprawdzono tylko w syntezie** ([ADR 0005](docs/adr/0005-straznik-i-limity.md)), więc nie strój jeszcze według nich prawdziwego pianina.

#### Test mikrofonu

„Diagnoza” → „Test mikrofonu” sprawdza, czy mikrofon nie poprawia dźwięku po swojemu: nie tłumi długich tonów, nie wyrównuje głośności i nie ucina pasma. Są dwa testy po 15 sekund: z głośnikiem komputera i z kamertonem. Ważniejszy jest kamerton, bo nie zależy od komputera ([ADR 0012](docs/adr/0012-test-mikrofonu.md)).

To samo zrobisz na nagraniach:

```bash
cargo run --release -p muzykant-cli -- mic kamerton.wav --fork 440
cargo run --release -p muzykant-cli -- mic-signal sygnal.wav       # do zagrania z telefonu
cargo run --release -p muzykant-cli -- mic nagranie.wav --signal
```

Plik `.exe` dla Windows buduje się w WSL (potrzebny `mingw-w64`):

```bash
rustup target add x86_64-pc-windows-gnu            # raz
cargo build --release --target x86_64-pc-windows-gnu -p muzykant-app
```

Pakiet `windows` potrzebuje przy tym ponad 2 GB RAM na jeden proces, więc przy 4 GB w WSL to się nie uda. Weź wtedy gotowy plik z CI: na GitHubie Actions → ostatni przebieg → artefakt `muzykant-windows` (trzeba być zalogowanym, plik znika po 14 dniach).

Wersję linuksową przy 4 GB RAM buduj na dwóch zadaniach (`CARGO_BUILD_JOBS=2`) i zostaw kilka GB wolnego na C:, bo tam rosną dysk i plik wymiany WSL.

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

| Faza | Pytanie |
|---|---|
| 0. Przygotowanie | Czy nagrania są czyste i powtarzalne? |
| 1. Syntezator | Czy program liczy poprawnie? |
| 2. Nastrojone pianino | Czy pomiar działa na prawdziwych strunach? |
| 3. Moje pianino | W jakim jest stanie? |
| 4. Pomiar na żywo | Czy to samo działa na żywo? |
| 5. Pierwsze strojenie | Czy da się tym stroić? |
| 6. Setup profesjonalny | Co daje lepszy sprzęt? |

Fazy, protokół nagrań i progi są w [rozdziale 12 bazy wiedzy](docs/KNOWLEDGE.md#12-fazy-i-etapy). Plan prac nad kodem: [`docs/ROADMAP.md`](docs/ROADMAP.md).

## Bezpieczeństwo

Struny pianina są pod dużym naciągiem i mogą pęknąć. Zakładaj okulary ochronne. Jeśli wysokość nie zmienia się mimo kręcenia, przestań: to może być zły kołek. Instrument niższy o ok. pół tonu lub z rdzą na strunach niech najpierw obejrzy stroiciel.

Apka łączy się z siecią tylko wtedy, gdy każesz jej sprawdzić nową wersję, i nie potrzebuje praw administratora. Co zapisuje, gdzie i jak zgłosić lukę: [`SECURITY.md`](SECURITY.md).

## Współpraca

Przed zmianami przeczytaj [`AGENTS.md`](AGENTS.md), a przed zmianą w pomiarze, krzywej lub akcjach także rozdziały 3, 4 i 6 [`docs/KNOWLEDGE.md`](docs/KNOWLEDGE.md). Commity według [Conventional Commits](https://www.conventionalcommits.org/pl/v1.0.0/).

## Licencja

[MIT](LICENSE)
