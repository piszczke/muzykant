# 0014. Sprawdzanie nowej wersji

Status: przyjęta, 2027-01-02. Zmienia ADR 0010 w jednym punkcie: apka ma teraz kod sieciowy.

## Kontekst
Od ADR 0013 wydania wychodzą same, czasem kilka jednego dnia. Kto nie zagląda na GitHub, nie dowie się o poprawce. Dotąd apka nie łączyła się z siecią i tak o sobie mówiła.

## Decyzja
**Pyta tylko użytkownik.** Na ekranie diagnozy jest przycisk „Sprawdź nową wersję” i zgoda na sprawdzanie przy każdym starcie, domyślnie wyłączona. Bez nich apka nie otwiera żadnego połączenia.

**Jedno pytanie.** `GET https://api.github.com/repos/piszczke/muzykant/releases/latest`, bez danych o użytkowniku, pianinie i komputerze. GitHub widzi adres IP i nazwę `muzykant`. Limit 10 sekund i 1 MB, tylko HTTPS, bez przekierowań.

**Odpowiedź jest niezaufana.** Apka czyta z niej trzy liczby wersji i nic więcej. Adres strony wydań jest wpisany w kod, więc podrobiona odpowiedź nie podsunie innego.

**Nic nie jest pobierane ani uruchamiane.** Pliki `.exe` nie są podpisane, więc apka nie miałaby jak sprawdzić, co pobrała.

**Szyfrowanie z Windows** (`ureq` z `native-tls`, czyli Schannel), więc certyfikaty aktualizuje system. Zestaw certyfikatów dołączany zwykle do `ureq` ma licencję CDLA-Permissive-2.0 spoza naszej listy i jest wyłączony.

## Odrzucone
- Sprawdzanie włączone od początku: łamie obietnicę daną w `SECURITY.md`.
- Samodzielna aktualizacja: bez podpisu to droga do podmiany programu.
- `curl.exe` z Windows: apka nie uruchamia innych programów.
- `rustls`: własne certyfikaty i więcej zależności.

## Skutki
- Działa tylko na Windows, bo tylko tam są wydania. Na Linuksie przycisk to mówi.
- Połączenie sprawdza CI na Windows, poza wydaniem, żeby awaria GitHuba go nie zatrzymała.
- Kto wyłączy sieć, nie straci niczego poza tą informacją.
