# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

Nakładka do Teamfight Tactics, która sama śledzi mecz. Jeden natywny plik `.exe` w Ruście: bez wciskania klawiszy, reklam, Overwolfa i przeglądarki w środku.

[English version](README.md)

![Plan kompozycji na planszy, podpowiedzi w sklepie i okienko](docs/plan.png)

![Okienko w trakcie meczu, poradnik kompozycji i lista zablokowanych postaci](docs/panels.png)

<sub>Obrazki z automatycznego testu, który rozgrywa udawany mecz na pustym tle.</sub>

## Co potrafi

- **Plan na planszy** - gdzie stoi każda postać kompozycji i co nosi. Na zajętym polu zostają same itemy i gwiazdki
- **Sklep** - etykieta nad kartami wartymi kupienia, z powodem: do planu, para, gwiazdka, odblokowuje inną postać
- **Itemy** - co zbudować i dla kogo, jakich komponentów szukać i czym zastąpić idealny item. Nie poleca drugiego itemu na efekt, który już masz
- **Augmenty** - ocena od S do D pod każdą kartą i najlepszy wybór dla kompozycji
- **Złoto** - kiedy wbić poziom, kiedy rollować i jaka jest szansa na trafienie
- **Kompozycje** - pasujące do tego, co masz, z planem B, itemami, augmentami i początkiem gry
- **Odblokowania** - zasada dla każdej zablokowanej postaci i Twój postęp tam, gdzie widać go na planszy
- **Rywale** - szansa na wygraną z każdym i kto trzyma Twoje postacie
- **Team Planner** - kod kompozycji kopiuje się po jej wybraniu, wystarczy wkleić go w grze
- **Ściąga** - kule z łupem, układy Twisted Fate, szanse w sklepie, sekrety i historia meczu
- Angielski i polski

Zrobiona pod Tocker's Trials, rankedy i Double Up.

## Ile zużywa

| | Jeden rdzeń CPU | |
|---|---|---|
| Czekanie na grę | 0,01% | |
| Spokojna część meczu | 0,5% | |
| Złoto i sklep zmieniają się bez przerwy | 1,5% | |
| Pamięć | | 57 MB |
| Plik do pobrania | | 0,8 MB |

Zmierzone w automatycznym teście na maszynie GitHuba, w 1920x1080. Program patrzy na kilka małych fragmentów ekranu i czyta fragment dopiero, gdy się zmieni. Animacje, przezroczystość i przejścia mają osobne wyłączniki.

## Jak zacząć

1. Pobierz ZIP z [Releases](https://github.com/enviGit/tft-live-overlay/releases) i rozpakuj.
2. Ustaw w grze **okno bez ramki**.
3. Uruchom `tft-live-overlay.exe`. Plik nie jest podpisany, więc Windows może ostrzec.
4. Wybierz kompozycję w okienku i graj. Okienko możesz położyć gdziekolwiek: program czyta grę pod nim.

Wymaga 64-bitowego Windows 10 lub 11, a czytanie pod okienkiem wersji 2004 lub nowszej. Ikony i kompozycje pobierają się przy pierwszym uruchomieniu. Polski włączysz w ustawieniach.

**F8** chowa i pokazuje wszystko.

## Stan prac

To wczesna wersja. Sprawdzona na nagraniach i udawanym meczu, testy w prawdziwych meczach dopiero się zaczynają. Jeśli jakaś liczba się nie zgadza, załóż zgłoszenie i dołącz `tft-live-report.txt`, który po meczu leży obok programu. Nie ma w nim nazw ani identyfikatorów graczy.

`?` znaczy, że wartości nie dało się odczytać.

## Jak to działa

Program czyta dwa pliki, które klient TFT sam zapisuje, i kilka małych fragmentów ekranu. Nie dotyka pamięci gry, niczego nie wstrzykuje, nie podsłuchuje sieci i nie wysyła do gry kliknięć. Szczegóły po angielsku: [How it works](docs/how-it-works.md).

**Zasady Riot.** Riot nie zgadza się na narzędzia, które doradzają na podstawie stanu gry albo pokazują przeciwników. Podpowiedzi zakupów i itemów, szansa na wygraną i rywale to robią. Używasz ich na własne ryzyko. W ustawieniach wyłączysz je przełącznikami „Podpowiedzi” oraz „Rywale i szansa”.

## Budowanie

Wymaga Rusta i narzędzi MSVC.

```sh
cargo build --release
cargo test
```

## Zastrzeżenie

To nieoficjalny projekt fanowski. Nie jest powiązany z Riot Games ani z żadnym ze źródeł danych, zatwierdzony przez nie ani sponsorowany.
