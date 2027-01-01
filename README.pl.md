# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

Nakładka do Teamfight Tactics, która sama śledzi mecz. Jeden natywny plik `.exe` w Ruście: bez wciskania klawiszy, reklam, Overwolfa i przeglądarki w środku.

[English](README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · **Polski** · [Português](README.pt.md)

![Plan kompozycji na planszy, podpowiedzi w sklepie i okienko](docs/plan.png)

![Trzy widoki okienka i poradnik kompozycji](docs/panels.png)

<sub>Obrazki z automatycznego testu, który rozgrywa udawany mecz na pustym tle.</sub>

## Co potrafi

- **Plan na planszy** - gdzie stoi każda postać kompozycji i co nosi, narysowane tak, żeby nie zasłaniać planszy. Znika na czas walki i wraca zaraz po niej. Są tam też idol z Rocka i instrumenty Beach Pop, jeśli poradnik podaje ich miejsce
- **Augmenty** - ocena od S do D pod każdą kartą. Gdy augment dotyczy cechy, której nie grasz, zobaczysz to zamiast oceny
- **Wybór itemów** - oceny pod kartami kowadła i skrzyni, razem z postaciami Twojej kompozycji, którym dany item się przyda
- **Augmenty, które przestawiają postacie** - przy Twin Guardians, Find Your Center i Strange Duet plan na planszy zmienia ustawienie
- **Kompozycje** - główne cechy z liczbą postaci, itemy, zamienniki, emblematy, augmenty, początek gry i to, czym różnią się inne warianty. Ulubione przypniesz gwiazdką
- **Późna gra** - kto dochodzi na 9 i 10 poziomie i kto kogo zastępuje
- **Odblokowania** - zasada dla każdej zablokowanej postaci, Twój postęp tam, gdzie widać go na planszy, i kogo wystawić. Przy Smeechu także kogo podmienić na jedną walkę
- **Encounter** - co jest wyjątkowego w tym meczu, odczytane z ekranu. W Tocker's Trials go nie ma, więc program o niego nie pyta
- **Team Planner** - kod kompozycji kopiuje się po jej wybraniu, wystarczy wkleić go w grze
- **Double Up** - osobna lista kompozycji według średniego miejsca w tym trybie. W trakcie takiego meczu oceny też się do niego dopasowują
- **Ściągi** - szanse w sklepie, układy Twisted Fate, kule z łupem, sekrety i historia meczu, w zakładkach i z obrazkami
- **Cztery widoki** - trzy leżą na grze: Pełny ze wszystkimi powodami, Zwarty z trzema najbliższymi krokami i planem albo Pasek, który podaje tylko następny krok. Szeroki to okno na drugi monitor, ze wszystkim obok siebie. Strzałka w rogu zwija panel do paska i rozwija go z powrotem
- **Aktualizacje** - nowa wersja instaluje się sama i włącza przy następnym uruchomieniu

Angielski, niemiecki, hiszpański, francuski, włoski, polski i brazylijski portugalski. Zrobiona pod Tocker's Trials, rankedy i Double Up.

### Na początku wyłączone

Riot nie pozwala innym programom doradzać na podstawie stanu gry ani pokazywać przeciwników. Te funkcje to robią, więc są wyłączone, dopóki sam ich nie włączysz w ustawieniach, na własne ryzyko.

**Podpowiedzi**

- **Co najpierw** - panel układa porady według tego, co nie może czekać: otwarty wybór, potem sklep, plansza, itemy i złoto. Pierwszy krok jest wyróżniony, a to, co ma czas, stoi niżej. W trakcie walki zmiany na planszy czekają na jej koniec, a przed karuzelą w górę idą komponenty
- **Sklep** - etykieta nad kartami wartymi kupienia, z powodem: do planu, para, gwiazdka, odblokowuje inną postać
- **Itemy** - co zbudować i dla kogo, kilka dobrych itemów do wyboru, gdy nie da się złożyć najlepszego, i jakiego komponentu szukać. Nie poleca drugi raz zmniejszania leczenia, pancerza ani odporności na magię. Pokazuje też itemy, które nosi nie ta postać, a usuwacz przedmiotów z Twojej ławki proponuje przed sprzedażą
- **Artefakty, radianty i emblematy** - komu dać to, co leży na ławce, według tego, jak kończyły się mecze z tym itemem. Emblemat potrafi też zwolnić miejsce: panel mówi, kto nie jest już potrzebny i kto będzie lepszy
- **Plansza** - kto z ławki albo ze sklepu by ją poprawił: pod następny próg cechy, pod plan albo jako 5-cost w późnej grze
- **Złoto** - kiedy wbić poziom, kiedy rollować i za kim, nawet za trzema postaciami naraz, oraz jaka jest szansa na następną kopię i na wszystkie brakujące
- **Trzy gwiazdki 4- i 5-costa** - ilu kopii brakuje, ile trzymają inni i jaka jest szansa za całe Twoje złoto. W meczach z innymi dopiero, gdy większość lobby ma 7 lub 8 poziom
- **Pasujące kompozycje** - według postaci, itemów, artefaktów, emblematów i encountera, z planem B
- **Augmenty i wybór itemów** - najlepszy wybór dla kompozycji. Przy Pandora's Items augmenty dające itemy liczą się bardziej, a panel mówi, który komponent zachować

**Rywale i szansa**

- Szansa na wygraną z każdym przeciwnikiem, co gra, z portretami i gwiazdkami, AD czy AP, i kto trzyma Twoje postacie
- Ostrzeżenie, gdy ktoś jest blisko trzech gwiazdek na 4- lub 5-coście, i ile kopii musisz trzymać, żeby go zablokować

**Kto jest w lobby**

- Ranga, średnie i ostatnie miejsca, ulubione carry z portretami, OTP i ich miejsce na tej postaci, wszystko od początku meczu, oraz kto pewnie sięgnie po Twoje postacie. Nicki pozostałych graczy trafiają w tym celu do [tactics.tools](https://tactics.tools/), gdzie są ich publiczne profile

## Ile zużywa

| | Jeden rdzeń CPU | |
|---|---|---|
| Czekanie na grę | 0,01% | |
| Spokojna część meczu | 0,7% | |
| Złoto i sklep zmieniają się bez przerwy | 3,0% | |
| Miga cały ekran | 11% | |
| Pamięć | | 63 MB |
| Plik do pobrania | | 1,4 MB |

Zmierzone w automatycznym teście na maszynie GitHuba, w 1920x1080. Program patrzy na kilka małych fragmentów ekranu i czyta fragment dopiero, gdy się zmieni. Animacje, przezroczystość i przejścia mają osobne wyłączniki.

## Jak zacząć

1. Pobierz `TFT-Live.zip` z [Releases](https://github.com/enviGit/tft-live-overlay/releases) i rozpakuj.
2. Ustaw w grze **okno bez ramki**.
3. Uruchom `TFT Live.exe`. Plik nie jest podpisany, więc Windows może ostrzec. Trzymaj go w osobnym folderze: trafiają tam ustawienia, ikony i aktualizacje.
4. Wybierz kompozycję w okienku i graj. Okienko przeciągniesz za górną część, gdzie chcesz: program czyta grę pod nim.

Wymaga 64-bitowego Windows 10 lub 11, a czytanie pod okienkiem wersji 2004 lub nowszej. Ikony i kompozycje pobierają się przy pierwszym uruchomieniu. Aktualizacje pochodzą z wydań w tym repozytorium i można je wyłączyć. Polski włączysz w ustawieniach.

**F8** chowa i pokazuje wszystko.

Klawisz sprzedaży program bierze z ustawień gry, więc od razu zauważa sprzedaż. Możesz go też wybrać w ustawieniach programu. Sprawdza tylko ten jeden klawisz, w trakcie meczu.

## Stan prac

To wczesna wersja. Sprawdzona na nagraniach i udawanym meczu, testy w prawdziwych meczach dopiero się zaczynają. Jeśli coś się nie zgadza, załóż zgłoszenie ze zrzutem ekranu. Okienko będzie na nim widać po włączeniu w ustawieniach „Widoczne na zrzutach”.

`?` znaczy, że wartości nie dało się odczytać. Encountery program rozpoznaje tylko w grze po angielsku i po polsku, w innych językach wybierz swój z listy. Wskazówki w poradnikach zostają w języku źródła, czyli głównie po angielsku.

## Jak to działa

Program czyta trzy pliki, które klient TFT sam zapisuje, Twój region z ustawień klienta Riot i kilka małych fragmentów ekranu. Nie dotyka pamięci gry, niczego nie wstrzykuje, nie podsłuchuje sieci i nie wysyła do gry kliknięć. Niczego nie zbiera: żadnych raportów, statystyk ani kont. Nic o meczu nie opuszcza Twojego komputera, poza nickami pozostałych graczy, jeśli włączysz analizę lobby. Szczegóły po angielsku: [How it works](docs/how-it-works.md).

## Budowanie

Wymaga Rusta i narzędzi MSVC.

```sh
cargo build --release
cargo test
```

Nowy język: skopiuj plik z [data/lang](data/lang), przetłumacz go i dopisz linię do `LANGUAGES` w `src/lang.rs`. `python tools/check_texts.py` pokaże, czego brakuje.

## Licencja i zastrzeżenie

Kod jest na [licencji MIT](LICENSE). Nazwy, obrazki i liczby z gry oraz wskazówki z poradników należą do innych i licencja ich nie obejmuje: [co należy do innych](THIRD-PARTY.md) (po angielsku).

To nieoficjalny projekt fanowski. Nie jest też powiązany z żadnym ze źródeł danych, zatwierdzony przez nie ani sponsorowany.

TFT Live isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
