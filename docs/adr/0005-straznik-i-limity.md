# 0005. Strażnik złego kołka i limity naciągu

Status: przyjęta, 2026-12-28. Progi są startowe: sprawdzone tylko w syntezie.

## Kontekst
Kręcenie nie tym kołkiem albo zbyt mocne podciąganie kończy się zerwaną struną. Apka nie widzi klucza. Wie tylko, o co poprosiła i co zrobiła struna przy kolejnym uderzeniu.

## Decyzja
Jedną strunę prowadzi `Guard` w `muzykant-core::tuning`. Zaczyna od uderzenia bez kręcenia.

| Próg | Wartość | Skutek |
|---|---|---|
| Krok próbny, dopóki struna nie zareaguje | 5 centów | mniejszy krok |
| Podciągnięcie w jednym kroku | 25 centów | podział na kroki |
| Uderzenia bez reakcji (ruch < 10% kroku i < 0,3 centa) | 2 | STOP |
| Ruch w złą stronę | 2 centy | STOP |
| Struna rośnie i jest ponad celem | 8 centów | STOP |
| Struna poniżej celu | 60 centów | STOP, to nie jest strojenie dokładne |
| Nieudane odczyty z rzędu w trakcie kręcenia | 2 | STOP |

STOP trzyma, aż użytkownik potwierdzi, że sprawdził kołek i kliny. Potem znów jest uderzenie bez kręcenia i krok próbny.

Rozdział 3.8 bazy wiedzy mówi o natychmiastowym STOP. Reagujemy przy drugim uderzeniu, bo pierwsze bez zmiany zwykle znaczy, że użytkownik jeszcze nie ruszył kołka. Ryzyko ogranicza krok próbny: niewłaściwa struna dostaje polecenia na najwyżej 2 × 5 centów.

Struna jest wskazywana z nazwy tylko przy klinach. `moved_string` odpowiada bez klinów tylko wtedy, gdy oba uderzenia pokazują wszystkie struny i pasuje jedno wyjaśnienie.

## Odrzucone
- STOP po pierwszym uderzeniu bez reakcji: fałszywe alarmy uczą klikać „dalej” bez patrzenia.
- Pełny krok od razu: do 50 centów na niewłaściwej strunie, zanim zadziała STOP.
- Czujnik kąta na kluczu: osobny sprzęt, może dojść później.

## Skutki
Długa droga w górę wymaga kilku uderzeń. Strażnik nie wykryje, że użytkownik przekręcił kołek dużo mocniej, niż prosiła apka, dopóki nie padnie następne uderzenie. Zmiana progu wymaga nowego ADR i testu.
