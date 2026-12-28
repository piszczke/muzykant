# 0009. Sygnały dźwiękowe i pedał

Status: przyjęta, 2026-12-28. Sprawdzone testami, ale nie z prawdziwym głośnikiem, mikrofonem i pedałem.

## Kontekst
Przy strojeniu obie ręce są zajęte, a wzrok jest na kołkach. Po każdym uderzeniu trzeba było spojrzeć na ekran, a po ustawieniu klinów sięgnąć do klawiatury.

## Decyzja
**Sygnały.** Po każdym zaliczonym uderzeniu apka gra jeden z sześciu krótkich sygnałów: naciągnij, poluzuj, uderz jeszcze raz, gotowe, spójrz na ekran, STOP. Różnią się rytmem i kierunkiem, nie tylko wysokością. Mówią dokładnie to, co karta. Są domyślnie włączone, wyłącza je `D`, a opcja `--silent` nie otwiera wyjścia audio.

**Apka nie słucha siebie.** Mikrofon łapie sygnał, a każdy ton wygląda jak uderzenie. Dwa takie nieudane odczyty po obrocie kołka dałyby fałszywe STOP. Dlatego uderzenie, które zaczęło się w trakcie sygnału lub do 0,5 s po początku jego ostatniego tonu, nie liczy się. Tak samo uderzenie przerwane sygnałem. Dotyczy to tylko mikrofonu: plik i pianino próbne głośnika nie słyszą.

**Pedał.** Pedały do przewracania stron udają klawiaturę i wysyłają PageDown/PageUp albo strzałki. W trakcie strojenia „dalej” potwierdza kliny lub poprawkę klawisza, a „wstecz” powtarza ostatni sygnał. Przytrzymanie pedału działa raz.

**STOP potwierdza się tylko spacją lub myszą.** Stopa mogła już być w drodze, gdy struna przestała reagować, a po STOP trzeba obejrzeć kołek.

Progi strażnika się nie zmieniają.

## Odrzucone
- Mowa zamiast sygnałów: dłuższa, więc dłużej trzeba czekać z uderzeniem.
- Wycinanie sygnału z nagrania: wymaga znajomości opóźnienia i odpowiedzi pokoju.
- Przejście dalej bez potwierdzenia klinów: apka nie widzi, czy są na miejscu.

## Skutki
- Uderzenie tuż po sygnale przepada i trzeba je powtórzyć.
- Głośnik Bluetooth spóźniony o ponad 0,5 s może zostać wzięty za strunę. Apka radzi użyć kabla lub słuchawek.
- Strzałki w trakcie strojenia nie zmieniają klawisza. Robią to przyciski „−” i „+” oraz kliknięcie w klawiaturę.
- Pedał działa tylko, gdy okno apki jest aktywne.
