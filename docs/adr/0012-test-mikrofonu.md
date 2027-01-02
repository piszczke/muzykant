# 0012. Test mikrofonu głośnikiem i kamertonem

Status: przyjęta, 2027-01-02. Progi sprawdzone tylko w syntezie, na symulowanych wadach.

## Kontekst
Mikrofony laptopów i słuchawek często obrabiają dźwięk pod rozmowy: tłumią szum, wyrównują głośność, wycinają ciszę i echo. Robi to sterownik, Windows albo sam układ mikrofonu. Długi dźwięk struny wygląda dla nich jak szum. Apka nie ma na to wpływu, bo `cpal` nie otwiera strumienia w trybie RAW, ale może to wykryć.

## Decyzja
Dwa testy po 15 sekund, bo każdy widzi coś innego.

| | Głośnik | Kamerton |
|---|---|---|
| Pasmo (110–7040 Hz) i szum w ciszy | tak | nie, ma jeden ton |
| Stała głośność | tak, ale winny może być głośnik | tak |
| Wysokość dźwięku | nie: głośnik i mikrofon laptopa mają zwykle wspólny zegar | tak, niezależny wzorzec |
| Tłumienie echa | przeszkadza, bo usuwa dźwięk własnego głośnika | nie działa na niego |

Dlatego **rozstrzyga kamerton**. Gdy wypadnie czysto, zmiana głośności w teście z głośnikiem nie skreśla mikrofonu. Skreślają go: same zera, bramka szumów, wąskie pasmo i zła wysokość.

| Próg | Wartość |
|---|---|
| Ton słyszalny | 12 dB nad szumem na tej samej częstotliwości |
| Zmiana głośności długiego tonu (5 s) | 3 dB |
| Ton cichszy o 20 dB | 17–23 dB |
| Wysokość z kamertonu | ±4 centy, bo tani lub ciepły kamerton myli się o 1–2 |
| Kamerton słychać | co najmniej 3 s |
| Kamerton nie cichnie | poniżej 0,15 dB/s |
| Kamerton gaśnie coraz szybciej | ponad 6 dB poniżej prostej |

Analiza jest w `muzykant-core::mic`. Wyniki testu nie trafiają do bazy, a pomiar strun się nie zmienia, więc `DSP_VERSION` zostaje.

## Odrzucone
- Sam głośnik: nie sprawdza wysokości, a tłumienie echa daje fałszywy alarm.
- Automatyczna poprawka wysokości według kamertonu: kamerton bywa mniej dokładny niż zegar karty dźwiękowej.
- Blokada strojenia po złym wyniku: progów nie sprawdzono na prawdziwych mikrofonach.

## Skutki
- Każdy mikrofon trzeba sprawdzić osobno. Zmiana wejścia kasuje wyniki z ekranu, ale ocenę (dobry, zły) apka pamięta pod nazwą mikrofonu w `settings.json` i przypomina ją przed diagnozą.
- Zmiana „ulepszeń audio” w Windows nie zmienia nazwy mikrofonu, więc stara ocena może się wtedy nie zgadzać. Po takiej zmianie test trzeba powtórzyć.
- Telefon może zastąpić głośnik: `muzykant-cli mic-signal` zapisuje sygnał, a `mic --signal` ocenia nagranie.
- Do sprawdzenia na sprzęcie: progi, głośność sygnału, kamerton na blacie.
