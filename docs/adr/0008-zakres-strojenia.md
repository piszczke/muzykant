# 0008. Zakres strojenia i taśma filcowa

Status: przyjęta, 2026-12-28. Sprawdzone tylko w syntezie.

## Kontekst
Strojenie zawsze obejmowało całą klawiaturę, czyli ponad 200 strun. Na pierwszą próbę baza wiedzy zaleca samą oktawę F3–F4, a przy poprawkach wystarczy kilka klawiszy. Apka nie znała też pracy z taśmą filcową, która wycisza boczne struny wielu klawiszy naraz.

## Decyzja
Przed listą kontrolną użytkownik wybiera zakres (`core::job`):

| Zakres | Klawisze | Kolejność |
|---|---|---|
| Całe pianino | wszystkie | F3–F4, w górę, w dół |
| Oktawa f–f¹ | 33–45 | w górę |
| Najgorsze | poza tolerancją w ostatniej diagnozie, do podanej liczby | od największego procentu rozstrojenia (ADR 0004) |
| Własny zakres | od–do | jak całe pianino |

Klawisze „niejasne” nie trafiają do najgorszych: diagnoza nie pokazała, że coś jest z nimi nie tak.

**Taśma.** Najpierw idą struny środkowe wszystkich klawiszy z trzema strunami, potem ich unisony. Klawisze z jedną i dwiema strunami są strojone jak zwykle, z klinami. Boczne struny celują w zmierzoną wysokość swojej środkowej. Dla rozrzuconych, najgorszych klawiszy taśma jest wyłączona.

Klawisz strojony ponownie jest kończony w całości, zanim apka wróci do kolejki.

Zakres żyje w pamięci apki, nie w bazie. Po wznowieniu wybiera się go od nowa, a struny już gotowe w tym runie zostają gotowe w każdym zakresie.

## Odrzucone
- Zakres zapisany w runie: wymaga migracji, a wybór to jedno kliknięcie.
- Taśma wyjmowana klawisz po klawiszu z dwiema strunami otwartymi: jeden mikrofon nie powie, która z nich jest która.

## Skutki
Z taśmą między strojeniem środkowej a bocznych mija dużo czasu i środkowa może opaść. Boczne trafią wtedy w starą wysokość, a wykryje to dopiero sprawdzenie całego klawisza (ADR 0007). „Zakończ” zamyka run, więc następny zakres zaczyna się z pustą listą gotowych strun.
