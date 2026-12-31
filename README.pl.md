# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

Nakładka do Teamfight Tactics, która sama śledzi mecz. Jeden natywny plik `.exe` w Ruście: bez wciskania klawiszy, reklam, Overwolfa i przeglądarki w środku.

[English version](README.md)

![Plan kompozycji na planszy, podpowiedzi w sklepie i okienko](docs/plan.png)

![Okienko w trakcie meczu, poradnik kompozycji i lista zablokowanych postaci](docs/panels.png)

<sub>Obrazki z automatycznego testu, który rozgrywa udawany mecz na pustym tle.</sub>

## Co potrafi

- **Plan na planszy** - gdzie stoi każda postać kompozycji i co nosi, narysowane tak, żeby nie zasłaniać planszy. Na zajętym polu zostają same itemy i gwiazdki
- **Augmenty** - ocena od S do D pod każdą kartą. Gdy augment dotyczy cechy, której nie grasz, zobaczysz to zamiast oceny
- **Kompozycje** - poradniki z itemami, zamiennikami, emblematami, augmentami i początkiem gry oraz tym, czym różnią się inne warianty. Ulubione przypniesz gwiazdką
- **Późna gra** - kto dochodzi na 9 i 10 poziomie i kto kogo zastępuje
- **Odblokowania** - zasada dla każdej zablokowanej postaci i Twój postęp tam, gdzie widać go na planszy
- **Encounter** - co jest wyjątkowego w tym meczu, odczytane z ekranu
- **Team Planner** - kod kompozycji kopiuje się po jej wybraniu, wystarczy wkleić go w grze
- **Ściąga** - kule z łupem, układy Twisted Fate, szanse w sklepie, sekrety i historia meczu
- **Aktualizacje** - nowa wersja instaluje się sama i włącza przy następnym uruchomieniu

Angielski, niemiecki, hiszpański, francuski, włoski, polski i brazylijski portugalski. Zrobiona pod Tocker's Trials, rankedy i Double Up.

### Na początku wyłączone

Riot nie pozwala innym programom doradzać na podstawie stanu gry ani pokazywać przeciwników. Te funkcje to robią, więc są wyłączone, dopóki sam ich nie włączysz w ustawieniach, na własne ryzyko.

**Podpowiedzi**

- **Sklep** - etykieta nad kartami wartymi kupienia, z powodem: do planu, para, gwiazdka, odblokowuje inną postać
- **Itemy** - co zbudować i dla kogo, kilka dobrych itemów do wyboru, gdy nie da się złożyć najlepszego, i jakiego komponentu szukać. Nie poleca drugi raz zmniejszania leczenia, pancerza ani odporności na magię
- **Artefakty, radianty i emblematy** - komu dać to, co leży na ławce
- **Złoto** - kiedy wbić poziom, kiedy rollować i jaka jest szansa na następną kopię i na wszystkie brakujące
- **Pasujące kompozycje** - według postaci, itemów, artefaktów, emblematów i encountera, z planem B
- **Augmenty** - najlepszy wybór dla kompozycji

**Rywale i szansa**

- Szansa na wygraną z każdym przeciwnikiem i kto trzyma Twoje postacie

## Ile zużywa

| | Jeden rdzeń CPU | |
|---|---|---|
| Czekanie na grę | 0,01% | |
| Spokojna część meczu | 0,5% | |
| Złoto i sklep zmieniają się bez przerwy | 2% | |
| Najgorszy przypadek, miga cały ekran | 7% | |
| Pamięć | | 48 MB |
| Plik do pobrania | | 1 MB |

Zmierzone w automatycznym teście na maszynie GitHuba, w 1920x1080. Program patrzy na kilka małych fragmentów ekranu i czyta fragment dopiero, gdy się zmieni. Animacje, przezroczystość i przejścia mają osobne wyłączniki.

## Jak zacząć

1. Pobierz ZIP z [Releases](https://github.com/enviGit/tft-live-overlay/releases) i rozpakuj.
2. Ustaw w grze **okno bez ramki**.
3. Uruchom `tft-live-overlay.exe`. Plik nie jest podpisany, więc Windows może ostrzec. Trzymaj go w osobnym folderze: trafiają tam ustawienia, ikony i aktualizacje.
4. Wybierz kompozycję w okienku i graj. Okienko możesz położyć gdziekolwiek: program czyta grę pod nim.

Wymaga 64-bitowego Windows 10 lub 11, a czytanie pod okienkiem wersji 2004 lub nowszej. Ikony i kompozycje pobierają się przy pierwszym uruchomieniu. Aktualizacje pochodzą z wydań w tym repozytorium i można je wyłączyć. Polski włączysz w ustawieniach.

**F8** chowa i pokazuje wszystko.

## Stan prac

To wczesna wersja. Sprawdzona na nagraniach i udawanym meczu, testy w prawdziwych meczach dopiero się zaczynają. Jeśli coś się nie zgadza, załóż zgłoszenie ze zrzutem ekranu. Okienko będzie na nim widać po włączeniu w ustawieniach „Widoczne na zrzutach”.

`?` znaczy, że wartości nie dało się odczytać. Encountery program rozpoznaje tylko w grze po angielsku i po polsku, w innych językach wybierz swój z listy. Wskazówki w poradnikach zostają w języku źródła, czyli głównie po angielsku.

## Jak to działa

Program czyta dwa pliki, które klient TFT sam zapisuje, i kilka małych fragmentów ekranu. Nie dotyka pamięci gry, niczego nie wstrzykuje, nie podsłuchuje sieci i nie wysyła do gry kliknięć. Niczego nie zbiera: żadnych raportów, statystyk ani kont. Szczegóły po angielsku: [How it works](docs/how-it-works.md).

## Budowanie

Wymaga Rusta i narzędzi MSVC.

```sh
cargo build --release
cargo test
```

Nowy język: skopiuj plik z [data/lang](data/lang), przetłumacz go i dopisz linię do `LANGUAGES` w `src/lang.rs`. `python tools/check_texts.py` pokaże, czego brakuje.

## Zastrzeżenie

To nieoficjalny projekt fanowski. Nie jest powiązany z Riot Games ani z żadnym ze źródeł danych, zatwierdzony przez nie ani sponsorowany.
