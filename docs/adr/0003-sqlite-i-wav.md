# 0003. SQLite i surowe nagrania WAV

Status: przyjęta, 2026-12-27

## Kontekst
Algorytm będzie się zmieniał, a przejście 88 klawiszy męczy i nie chcemy go powtarzać.

## Decyzja
Pomiary w SQLite, w Hz, z `dsp_version`. Obok surowe WAV każdego uderzenia, żeby stary run dało się przeliczyć.

## Odrzucone
- Same pomiary: po zmianie algorytmu nie da się porównać runów.
- Centy w bazie: tracą sens po zmianie krzywej.

## Skutki
Run zajmuje dziesiątki MB. Zmiana schematu wymaga migracji.
