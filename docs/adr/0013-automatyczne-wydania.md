# 0013. Automatyczne wydania

Status: przyjęta, 2027-01-02. Zastępuje część ADR 0006 o ręcznym uruchamianiu.

## Kontekst
Po każdym scaleniu właściciel musiał jeszcze uruchomić `Release`, a numer wersji trzeba było wpisać wcześniej na gałęzi. Wydanie 0.2.0 czekało przez to mimo scalonych zmian.

## Decyzja
- Scalenie do `main` uruchamia `Release`. Wydanie powstaje, gdy od ostatniego tagu doszedł `feat` albo zmiana niezgodna. Liczy się typ commita, a nie nazwa gałęzi.
- Same `fix` i `perf` wchodzą do następnego wydania. Można je wydać od razu ręcznie: Actions → Release → Run workflow.
- Kolejność: numer z historii, całe CI i build z tym numerem, a dopiero po sukcesie commit `chore: release X.Y.Z` na `main`, tag i pliki. Gdy coś się nie uda, `main` zostaje bez zmian.
- Wydania idą pojedynczo. Gdy `main` zmieni się w trakcie budowania, GitHub odrzuca commit z numerem i przebieg kończy się błędem. Zmiany wydaje następny przebieg.
- Prawo zapisu ma tylko ostatni krok, jak w ADR 0010.

## Odrzucone
- Wydanie po każdym scaleniu, także z dokumentacją: dużo wersji bez różnicy dla użytkownika.
- Numer wpisywany na gałęzi: dwie gałęzie naraz dostają ten sam numer.
- Numer tylko w tagu: program zbudowany ze źródeł wydania pokazywałby starą wersję.

## Skutki
- **Scalenie jest teraz decyzją o wydaniu**, więc próba na prawdziwym sprzęcie musi być przed nim, na pliku z CI.
- Po wydaniu na `main` przybywa commit, który trzeba pobrać przed następną gałęzią.
- Włączenie ochrony `main` zablokuje ten commit, dopóki workflow nie dostanie wyjątku.
