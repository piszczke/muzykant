# Bezpieczeństwo

## Zgłaszanie luk

Zakładka **Security → Report a vulnerability** w tym repozytorium. Jeśli jej nie widzisz, załóż issue z prośbą o kontakt, bez opisu luki. Poprawki trafiają do najnowszego wydania; starsze nie są wspierane.

## Co apka robi na komputerze

- **Łączy się z siecią tylko na życzenie**: przycisk „Sprawdź nową wersję” pyta GitHub o numer ostatniego wydania. Sprawdzanie przy starcie jest domyślnie wyłączone. Żadnych kont, telemetrii ani automatycznych aktualizacji ([ADR 0014](docs/adr/0014-sprawdzanie-wersji.md)).
- **Nie potrzebuje praw administratora** i niczego nie instaluje.
- **Mikrofon** jest otwarty od startu, gdy jest wybrany jako wejście. Miernik niczego nie zapisuje. Przy diagnozie i strojeniu każde zaliczone uderzenie trafia na dysk jako kilkusekundowe nagranie, więc może się w nim znaleźć też rozmowa w tle.
- **Dane** leżą w `%LOCALAPPDATA%\muzykant` (Windows) albo `~/.local/share/muzykant` (Linux). Przycisk „Cofnij” wyklucza odczyt z wyników, ale nagranie zostaje. Wszystko usuniesz, kasując ten folder.

## Cudze pliki

Nagrania i bazę od kogoś innego apka traktuje jako niezaufane. Mimo to dbaj o to, skąd pochodzą. Pobrany program rozpakuj do osobnego folderu, a nie wprost do folderu z pobranymi plikami.
