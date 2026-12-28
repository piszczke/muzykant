# 0001. Natywna apka na Windows zamiast strony

Status: przyjęta, 2026-12-27

## Kontekst
Stroik potrzebuje surowego dźwięku z mikrofonu i płynnego wodospadu na Surface.

## Decyzja
Jeden plik `.exe` w Ruście, dźwięk przez `cpal`. Rdzeń nie ma I/O, więc da się go użyć gdzie indziej.

## Odrzucone
- Strona w WASM: przeglądarka obrabia dźwięk, a mikrofon poza `localhost` wymaga HTTPS. Zostaje planem B.
- Tauri, Dioxus: strumień klatek szedłby przez most do JS.

## Skutki
Telefon nie działa bez wersji web. `.exe` budujemy skrośnie w WSL i w CI.
