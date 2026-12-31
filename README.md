# TFT Live Overlay

Prywatny projekt: własna nakładka do TFT w Ruście, która odświeża się sama podczas gry. Bez reklam, płatnych funkcji i animacji. Działa bez Overwolfa i nie czyta pamięci gry.

Na razie to prototyp. Pokazuje:

| Dane | Skąd | Kiedy się zmieniają |
|---|---|---|
| Start i koniec meczu, tryb, planowanie lub walka | log klienta TFT | od razu |
| HP (życia w Tocker's Trials), plansza, gwiazdki, przedmioty | plik statystyk klienta TFT | na starcie każdej walki |
| Runda, poziom, XP, złoto, sklep | małe wycinki ekranu | poniżej sekundy po zmianie |

Prototyp tylko pokazuje dane. Nie podpowiada, co kupić.

## Jak sprawdzić na PC z grą

1. Wejdź w ostatni zielony przebieg w zakładce [Actions](https://github.com/enviGit/tft-live-overlay/actions) i pobierz `tft-live-overlay-x64`.
2. Rozpakuj i uruchom `tft-live-overlay.exe`. Program nie jest podpisany, więc Windows może ostrzec.
3. Ustaw w TFT okno bez ramki i zagraj mecz. Okienko można przeciągnąć myszą, krzyżyk je zamyka.
4. Po meczu obok programu leży `tft-live-raport.txt`: co i kiedy się zmieniło oraz ile kosztowało CPU. Nie ma w nim nazw ani identyfikatorów graczy.

W sklepie `-` to pusta karta. `?` w dowolnym miejscu znaczy, że wartości nie dało się odczytać.

## Dokumenty

- [Skąd wziąć dane na żywo](docs/research.md)
- [Zasady pracy](AGENTS.md)

Projekt nie jest powiązany z Riot Games ani przez Riot Games zatwierdzony.
