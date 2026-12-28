# 0007. Próba trzymania i sprawdzenie całego klawisza

Status: przyjęta, 2026-12-28. Progi są startowe: sprawdzone tylko w syntezie.

## Kontekst
Struna była gotowa po jednym dobrym odczycie. Kołek i naciąg potrafią jednak puścić przy mocniejszym graniu, a wysokość chóru może się przesunąć po wyjęciu klinów. Apka mówiłaby „gotowe” o klawiszu, który nie stroi.

## Decyzja
**Próba trzymania.** Gdy struna, której kołek ruszano, wejdzie w tolerancję, `Guard` prosi o mocne uderzenia bez dotykania klucza.

| Próg | Wartość | Skutek |
|---|---|---|
| Kolejne uderzenia w tolerancji | 2 | struna gotowa |
| Ruch między uderzeniami | 0,5 centa | liczenie od nowa |
| Wyjście poza tolerancję | jak dotąd | znowu strojenie |

Struna, która stroi od pierwszego uderzenia, nie przechodzi próby, bo nikt nie ruszał jej kołka. Po STOP próba jest zawsze. Nieudany odczyt w trakcie próby niczego nie zalicza ani nie cofa.

**Cały klawisz.** Po ostatniej strunie klawisza z dwiema lub trzema strunami apka każe wyjąć kliny i uderzyć raz. Ocenia go ta sama reguła co w diagnozie: odchyłka do 2 centów i rozjazd do 1 centa. Gdy strun nie da się rozdzielić, klawisz przechodzi, bo każdą zmierzono wcześniej osobno, a karta podaje, jaki rozjazd mógł zostać niezauważony. Gdy nie przechodzi, można uderzyć jeszcze raz, poprawić cały klawisz albo iść dalej. Apka nie zgaduje, która struna się przesunęła.

Odczyt całego klawisza trafia do bazy jako uderzenie bez numeru struny. Schemat się nie zmienia.

Progi strażnika z ADR 0005 zostają bez zmian.

## Odrzucone
- Próba dla każdej struny: dwa zbędne uderzenia tam, gdzie nikt nie kręcił.
- Automatyczne wskazanie struny po wyjęciu klinów: jeden mikrofon tego nie wie.
- Blokada przejścia dalej: na starym pianinie klawisz może nigdy nie przejść.

## Skutki
Strojenie trwa dłużej: dwa uderzenia na ruszaną strunę i jedno na klawisz. Apka nie wie, jak mocno użytkownik uderza. Po przerwaniu pracy między ostatnią struną a sprawdzeniem klawisz nie zostanie już sprawdzony, a wykryje to dopiero nowa diagnoza. Na prawdziwym pianinie trzeba potwierdzić, czy 0,5 centa nie jest zbyt surowe.
