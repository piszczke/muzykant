# muzykant

Stroik do pianina w Ruście. Mierzy 88 klawiszy, liczy krzywą docelową dla konkretnego instrumentu i mówi, którą strunę i o ile naciągnąć. Docelowo natywna apka na Windows w jednym pliku `.exe`.

![Szkic interfejsu: widmo i wodospad nad mapą klawiszy, karta akcji, igła i chór strun](ui-szkic.png)

*Zrzut z prototypu, na danych syntetycznych.*

> **Status: początek prac.** Stroika do użycia na instrumencie jeszcze nie ma. Repo zawiera bazę wiedzy, prototyp interfejsu i symulacje, na których opierają się decyzje.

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
| [`KNOWLEDGE.md`](KNOWLEDGE.md) | Teoria, algorytmy, architektura, sprzęt, etapy i źródła |
| [`AGENTS.md`](AGENTS.md) | Zasady pracy z kodem, testy, commity |
| `main.rs`, `Cargo.toml` | Prototyp interfejsu w `egui` z wbudowanym syntezatorem |
| `physics.py` | Inharmoniczność, krzywa docelowa, obrót kołka, dudnienia |
| `sim.py` | Dokładność pomiaru jednej struny w szumie |
| `unison.py` | Kiedy w widmie widać osobne struny chóru |
| `cog.toml` | Reguły commitów dla cocogitto |

Układ `crates/`, `lab/` i `docs/` oraz polecenia `cargo` opisane w `AGENTS.md` to stan docelowy.

## Uruchomienie

### Symulacje

Potrzebny Python 3 z `numpy` i `scipy`:

```bash
python3 -m venv ~/.venvs/muzykant
~/.venvs/muzykant/bin/pip install numpy scipy

~/.venvs/muzykant/bin/python physics.py   # poniżej sekundy
~/.venvs/muzykant/bin/python unison.py    # ok. 30 s
~/.venvs/muzykant/bin/python sim.py       # ok. 10 minut
```

### Prototyp interfejsu

Potrzebny Rust 1.95 lub nowszy, a na Debianie i Ubuntu także `pkg-config` i `libasound2-dev`. Plik `main.rs` leży poza `src/`, gdzie szuka go Cargo, więc na razie trzeba go skopiować:

```bash
mkdir -p /tmp/muzykant-proto/src
cp Cargo.toml /tmp/muzykant-proto/
cp main.rs /tmp/muzykant-proto/src/
cd /tmp/muzykant-proto && cargo run --release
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

Kryteria ukończenia etapów są w [rozdziale 12 bazy wiedzy](KNOWLEDGE.md#12-etapy).

## Bezpieczeństwo

Struny pianina są pod dużym naciągiem i mogą pęknąć. Zakładaj okulary ochronne. Jeśli wysokość nie zmienia się mimo kręcenia, przestań: to może być zły kołek. Instrument niższy o ok. pół tonu lub z rdzą na strunach niech najpierw obejrzy stroiciel.

## Współpraca

Przed zmianami przeczytaj [`AGENTS.md`](AGENTS.md), a przed zmianą w pomiarze, krzywej lub akcjach także rozdziały 3, 4 i 6 [`KNOWLEDGE.md`](KNOWLEDGE.md). Commity według [Conventional Commits](https://www.conventionalcommits.org/pl/v1.0.0/).

## Licencja

[MIT](LICENSE)
