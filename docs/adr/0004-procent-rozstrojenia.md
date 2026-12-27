# 0004. Procent rozstrojenia

Status: przyjęta, 2026-12-27

## Kontekst
Użytkownik chce jednej liczby na klawisz, a błąd ma dwie składowe: położenie i rozjazd strun.

## Decyzja
`max(|offset|, spread)` obcięte do 100, gdzie 1 cent = 1% półtonu. UI pokazuje, co przeważyło. Wynik instrumentu to odsetek klawiszy w tolerancji. Gdy strun nie da się rozdzielić, `spread` jest nieznany i UI to mówi; nie podstawiamy zera.

## Odrzucone
Suma składowych i średnia ważona: wymagają wag, których nie umiemy uzasadnić.

## Skutki
Liczba nie sięga powyżej 100%. Instrument niższy o pół tonu ma same setki i dostaje osobne ostrzeżenie.
