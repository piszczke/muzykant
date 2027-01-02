# 0006. Wersje i wydania

Status: przyjęta, 2026-12-28. Ręczne uruchamianie wydań zastąpił [ADR 0013](0013-automatyczne-wydania.md).

## Kontekst
Numer wersji ma wynikać z Conventional Commits i SemVer (`AGENTS.md`), ale `cog` 7.0 nie czyta repo z obiektami SHA-256. Pobrany `.exe` nie mówił też, czym jest: Windows nie pokazywał nazwy, wersji ani autora.

## Decyzja
- `tools/version.py` liczy wersję z commitów od ostatniego tagu `vX.Y.Z` według tabeli z `AGENTS.md`. Jedno miejsce z numerem: `[workspace.package]` w `Cargo.toml`.
- Wydanie robi workflow `Release`, uruchamiany ręcznie na `main`. Sprawdza numer, puszcza całe CI, tworzy tag i wydanie z `.zip`, sumami SHA-256 i licencjami bibliotek. Gdy numer się nie zgadza, przerywa.
- Numer bez dopisku ma tylko plik z wydania. Inne buildy mają dopisek: `0.1.0+57db008` z CI, `0.1.0+local` z komputera.
- Oba programy mają zasób Windows: ikonę, nazwę, opis, wersję, licencję i manifest bez podnoszenia uprawnień. Robi to `winresource` (MIT, tylko przy budowaniu).

## Odrzucone
- Tag po każdym scaleniu do `main`: wydanie ma być decyzją właściciela.
- `cog bump`: nie działa z tym repo.
- `CHANGELOG.md` w repo: opis wydania powstaje z tych samych commitów.

## Skutki
Zasób Windows opisuje plik, ale go nie uwiarygadnia. SmartScreen patrzy na podpis i reputację, a plik bez podpisu zaczyna od zera przy każdej wersji. Podpis cyfrowy to osobna decyzja: wymaga certyfikatu na nazwisko właściciela albo zgłoszenia projektu do SignPath Foundation. Workflow buduje wszystko z repo, więc krok podpisania można wstawić przed pakowaniem.
