# 0010. Bezpieczeństwo aplikacji i komputera użytkownika

Status: przyjęta, 2026-12-30, po audycie kodu, zależności, CI i wydania 0.1.0.

## Kontekst
Apka działa z prawami zwykłego użytkownika. Nie ma kodu sieciowego (od [ADR 0014](0014-sprawdzanie-wersji.md) pyta o nową wersję, gdy użytkownik tego chce), nie uruchamia innych programów, a nasz kod nie używa `unsafe`. Obce dane wchodzą do niej czterema drogami: mikrofon, plik WAV, folder z bazą i to, co system wczyta razem z programem. Piąta droga to łańcuch dostaw: paczki, akcje GitHuba i plik wydania.

Audyt pokazał, że apka ufała bazie i nagłówkom WAV. Każdą z tych luk potwierdza test w `crates/muzykant-store/tests/hostile.rs`. Wszystkie wymagały otwarcia cudzego pliku.

## Decyzja

**Baza to dane, nie program.** Wyzwalacze i widoki są wyłączone, schemat jest niezaufany, SQLite działa w trybie obronnym. Ścieżka nagrania musi mieć postać `wav/…/….wav`; inaczej obca baza kazałaby otworzyć dowolny plik, a na Windows ścieżka sieciowa wysłałaby dane logowania na cudzy serwer.

**Cel strojenia musi mieć sens.** Od krzywej zależy, jak mocno użytkownik naciągnie strunę.

| Próg | Wartość | Skutek |
|---|---|---|
| Krzywa od stroju równomiernego | 100 centów | nie da się do niej stroić; uszkodzona w bazie jest liczona od nowa |
| Zapisana struna od krzywej | 5 centów | uznana za niegotową, nic za nią nie idzie |
| A4 | 380–480 Hz | krzywa odrzucona |

To dodatkowe blokady. Progi strażnika z ADR 0005 zostają bez zmian.

**WAV.** Częstotliwość próbkowania 8–384 kHz i najwyżej 200 mln próbek, bo od obu zależy ilość zajętej pamięci.

**Nagrania są prywatne.** Nowy folder danych na Linuksie ma prawa 0700. Na Windows leży w profilu użytkownika.

**Biblioteki tylko z System32.** Windows szuka DLL najpierw obok programu, czyli często w folderze pobranych plików. Program jest linkowany z `/DEPENDENTLOADFLAG:0x800`, a CI podkłada obok niego fałszywe pliki i sprawdza, czy się uruchomi (`tools/pe_flags.py`).

**Łańcuch dostaw.** `cargo deny check` sprawdza też znane podatności: przy każdej zmianie, przed wydaniem i co tydzień (`audit.yml`). Akcje GitHuba są przypięte do commitów. Wydanie nie korzysta z pamięci podręcznej CI, a prawo do publikacji dostaje tylko ostatni krok.

## Odrzucone
- `SetDefaultDllDirectories` przy starcie: objęłoby też biblioteki ładowane później przez `wgpu` (np. `d3d12.dll`, `vulkan-1.dll`), ale wymaga `unsafe` i prób na prawdziwych kartach graficznych. Do osobnej decyzji.
- Szyfrowanie nagrań: chroni tylko przed kimś, kto i tak ma dostęp do konta użytkownika.

## Skutki
- Bazy z ręcznie dopisaną ścieżką nagrania się nie otworzą.
- Świeżo zgłoszona podatność w zależności zatrzyma CI także przy niezwiązanej zmianie. To celowe.
- Pliki `.exe` nadal nie są podpisane, a suma kontrolna leży obok nich, więc nie chroni przed przejęciem konta GitHub.
