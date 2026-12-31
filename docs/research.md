# Skąd wziąć dane na żywo z TFT

Stan na 2026-12-31, set 19. Oznaczenia:

- **[dok]** - przeczytane w oficjalnej dokumentacji
- **[kod]** - zmierzone przez autorów innych projektów, widoczne w ich publicznym kodzie lub notatkach
- **[?]** - nie potwierdzone, do sprawdzenia na PC z grą

## Wniosek

1. MetaTFT bierze dane najpewniej z Overwolfa. Własna aplikacja na Overwolfie, bez reklam i na własny użytek, nie przejdzie ich zasad.
2. Port 2999 i API klienta League nie dają nic z meczu TFT. Od listopada 2026 TFT to osobny klient na Unreal Engine 5, który nie wystawia żadnego lokalnego API.
3. Ten klient sam zapisuje na dysk dwa pliki. Z nich da się odczytać na żywo fazy gry, HP i planszę, prawie bez kosztu CPU i bez dotykania gry.
4. Czego nie ma w plikach (złoto, poziom, sklep, ławka, augmenty), to trzeba czytać z ekranu, ale tylko gdy dany fragment się zmieni.

Wybrane podejście: **pliki klienta + małe wycinki ekranu**, w Ruście. Bez czytania pamięci i bez Overwolfa, dla Tocker's Trials, Ranked i Double Up. Najsłabszy punkt: Riot tych plików nie dokumentuje i może je wyłączyć w dowolnym patchu.

## Porównanie źródeł

| Źródło | Co daje | Opóźnienie | Koszt CPU | Riot | Ryzyko |
|---|---|---|---|---|---|
| Overwolf Game Events | prawie wszystko: plansza, ławka, sklep, augmenty, złoto, XP, HP, runda, przeciwnicy, karuzela | dokumentacja nie podaje | brak oficjalnych liczb | wymaga zgody Riot | aplikacja nie przejdzie akceptacji Overwolfa |
| Live Client Data (port 2999) | dla TFT nic | - | - | API dla League | nie dotyczy |
| API klienta League (LCU) | w meczu nic; po meczu końcowe plansze | po meczu | mały | "not officially supported" | małe, ale bez pożytku na żywo |
| Pliki klienta TFT | start i koniec meczu, fazy, HP i plansze (jednostki, gwiazdki, przedmioty) | log: od razu; plansza: na starcie walki | w prototypie blisko 0% | nie wymienione w zasadach | format może zniknąć |
| Wycinki ekranu | złoto, poziom, runda, sklep, augmenty, HP | w prototypie poniżej 1 s | w prototypie ok. 2% rdzenia | nie wymienione w zasadach | psuje się po zmianie HUD |
| Pamięć gry, wstrzykiwanie | - | - | - | **zakazane**, blokowane od 6.10.2026 | nie robimy |

## 1. Overwolf Game Events

Co daje **[dok]** ([lista zdarzeń TFT](https://dev.overwolf.com/ow-native/live-game-data-gep/supported-games/teamfight-tactics/)):

- `me`: złoto, poziom i XP, HP, miejsce
- `store`: sklep; `board`: plansza własna i przeciwnika; `bench`: ławka i przedmioty
- `match_info`: runda, typ i wynik rundy, przeciwnik, statystyki walki
- `roster`: HP i poziom wszystkich graczy; `augments`; `carousel`

[Status zdarzeń](https://game-events-status.overwolf.com/28164_prod.json) dla TFT był 2026-12-31 sprawny. Przy augmentach Overwolf ostrzega, że pokazywanie tych danych łamie zasady Riot i "can result in banning".

Dlaczego nie dla nas **[dok]** ([wymagania](https://dev.overwolf.com/ow-native/getting-started/guidelines-and-requirements)):

- "Personal-use apps" są odrzucane, aplikacja musi być dla wszystkich graczy w ich sklepie
- "Non-monetized apps" też: trzeba użyć ich reklam albo ich subskrypcji
- jednorazowa bezzwrotna opłata za konto (oddawana dopiero przy pierwszej wypłacie z zarobków)
- niepubliczną aplikację wczyta tylko [konto z białej listy](https://dev.overwolf.com/ow-native/reference/ow-sdk-introduction)
- przy grach Riot potrzebna [osobna zgoda Riot](https://dev.overwolf.com/ow-native/guides/game-compliance/riot-games)
- wersja Electron (ow-electron) ma te same wymagania

Koszt klienta: Overwolf nie publikuje pomiarów. Są tylko zgłoszenia użytkowników, np. [7-12% CPU w spoczynku](https://discuss.developers.overwolf.com/t/overwolf-settings-main-cpu-usage/297) (znam tylko fragment z wyszukiwarki, strona nie odpowiadała). Najpewniej zmierzyć to samemu w Menedżerze zadań przy włączonym MetaTFT.

### Skąd ma dane MetaTFT

Ich [strona](https://metatft.overwolf.com/) i [opis](https://ghost.metatft.com/how-to-use-the-metatft-app) mówią, że aplikacja działa na Overwolfie i dzięki temu reaguje na grę. Nigdzie nie piszą wprost "Game Events", więc to mocna poszlaka, nie potwierdzony fakt.

Wersja "standalone" (Electron, 134,5 MB) też jest pobierana ze strony Overwolfa. Overwolf ma własną odmianę Electrona ([ow-electron](https://dev.overwolf.com/ow-electron/getting-started/onboarding-resources/ow-electron-technical-overview)) z modułem zdarzeń `gep`, który [wczytuje się tylko w aplikacji zarejestrowanej i podpisanej przez Overwolf](https://github.com/overwolf/ow-electron-packages-sample). Najpewniej więc "bez Overwolfa" znaczy: bez osobnego klienta, ale z jego modułem w środku. Nie jest to potwierdzone, bo strona MetaTFT tego nie opisuje. Z tego powodu nie ma tu drogi do skopiowania.

## 2. Port 2999 i LCU

- [Dokumentacja Riot](https://developer.riotgames.com/docs/lol) opisuje port 2999 tylko przy League. [Dokumentacja TFT](https://developer.riotgames.com/docs/tft) nie ma żadnego API na żywo. **[dok]**
- W starym kliencie port odpowiadał też w TFT, ale złoto było błędne: to było ukryte złoto z League ([zgłoszenie 865](https://github.com/RiotGames/developer-relations/issues/865)).
- W nowym kliencie nic nie słucha na 2999. Niezależnie stwierdziły to [league-rpc](https://github.com/Its-Haze/league-rpc/blob/HEAD/docs/adr/0007-tft-client-as-a-second-presence-source.md) i [Amberstone](https://github.com/Remus3/Amberstone/blob/HEAD/docs/TFT_PROGRAM.md). **[kod]**
- Klient League podczas meczu TFT stoi bezczynnie. Amberstone przejrzał około 1450 funkcji LCU i nie znalazł nic z trwającej rundy. **[kod]**

## 3. Pliki klienta TFT

Folder `%LOCALAPPDATA%\TFT\Saved\Logs\`. Oba czytamy tylko do odczytu.

### `TFTEoGStats.json` (około 11 KB)

- HP, miejsce i plansza każdego gracza: jednostki, gwiazdki, przedmioty, koszt **[kod]**
- **nie ma**: ławki, pozycji na heksach, złota, poziomu, rundy; pole augmentów bywa puste **[kod]**
- zapisywany na starcie walki i przy eliminacji gracza, więc w fazie planowania pokazuje stan z poprzedniej walki; Amberstone zmierzył medianę opóźnienia 34 s **[kod]**
- działa na secie 19 ([test-trackers](https://github.com/pablopopeye2/test-trackers), kod sprawdza `TFTSet19`) i w Tocker's Trials, gdzie HP to liczba żyć ([tft-archipelago](https://github.com/Alpaka623/tft-archipelago)) **[kod]**
- sprzeczność: na Androidzie (18.2) [mactician](https://github.com/tweet9ra/mactician) widział ten plik tylko po meczu. Na PC trzy projekty widzą zapis co rundę.

### `TFT.log` (do około 24 MB na mecz)

- wejście i wyjście z meczu, numer kolejki, fazy (`ETFTPhaseType::...`), wygrana walka, awans jednostki na 2 i 3 gwiazdki **[kod]**
- fazy są niepełne: wpis powstaje przy sprzątaniu pamięci, więc nie wolno liczyć z nich rundy **[kod]**
- w tym samym logu są dane logowania i czat: wybieramy tylko znane linie, reszty nie zapisujemy ani nie wysyłamy

## 4. Wycinki ekranu

- Riot nie wspomina o przechwytywaniu ekranu ani OCR w żadnym z przeczytanych dokumentów. To nie jest zgoda.
- Pomiary z `tft-lite-overlay` w CI, 1920x1080: pełny skan około 500 ms CPU, trzy nazwy augmentów co 1,2 s około 19% jednego rdzenia. Ciągły pełny odczyt odpada.
- Tańszy sposób: brać kilka małych wycinków, porównywać skrót obrazu i czytać tekst tylko po zmianie. Fazy z logu mówią, kiedy w ogóle patrzeć.
- Amberstone czyta tak rundę, złoto i poziom z trafnością 96-100% na swoich nagraniach w 2560x1440. **[kod]** Dla 1920x1080 trzeba to zmierzyć **[?]**.
- W `tft-lite-overlay` nie udały się: małe procenty szans w sklepie i rozpoznawanie modeli postaci. Modele przestają być problemem, bo planszę daje plik.

## Zasady Riot

### Vanguard i pamięć gry

- Od 6.10.2026 Riot blokuje obcym programom dostęp do pamięci gry, także w TFT. Znane narzędzia mają czas do kwietnia 2027 na przejście na oficjalne API ([komunikat](https://support.riotgames.com/en-us/riot/performance/game-memory-access-removed-for-third-party-apps)). **[dok]**
- Ten sam komunikat nazywa oficjalne API jedynym dozwolonym sposobem pobierania danych z gry. Brane dosłownie obejmuje to też pliki i ekran. **[dok]**
- Na pytanie o bana odpowiada: "This change does not result in bans by itself". **[dok]** Dla czytania plików i ekranu nie znalazłem ani zakazu, ani zapewnienia, że jest bezpieczne.
- Wniosek własny: jeśli zdarzenia Overwolfa opierają się na pamięci gry, po kwietniu 2027 część funkcji MetaTFT może zniknąć. Nie znalazłem potwierdzenia, na czym się opierają.

### Co wolno pokazywać ([zasady TFT](https://developer.riotgames.com/docs/tft))

| Funkcja | Zasady |
|---|---|
| Stała lista kompozycji, przedmioty, pozycje | wolno, także w trakcie gry |
| Rada zależna od stanu gry ("kup to teraz") | nie wolno |
| Plansze i zagrania przeciwników | nie wolno, wprost wymienione |
| Procent wygranych augmentów | TFT: zakaz dla augmentów Legend; [zasady ogólne](https://developer.riotgames.com/policies/general): zakaz dla wszystkich |
| Reklamy w grze | nie wolno |
| Rejestracja aplikacji | wymagana, gdy produkt służy graczom |

Trener na żywo, który mówi co kupić, łamie te zasady niezależnie od źródła danych. Dlatego kod ma dwie osobne warstwy: **dane na żywo** i **porady**. Drugą można wyłączyć. Plansze przeciwników są w pliku, ale domyślnie ich nie czytamy.

Riot zapowiada na 2027 przepisanie zasad ([grudzień 2026](https://developer.riotgames.com/devrel-update-december-2026.html)), warto wtedy wrócić do tej tabeli.

### MetaTFT jako źródło statystyk

Ich [robots.txt](https://www.metatft.com/robots.txt) (odczyt z 2026-12-31) wymaga pisemnej zgody na pobieranie danych i użycie ich API, także w projektach prywatnych. Decyzja z 2026-12-31: nie korzystamy z nich, tutaj ani w `tft-lite-overlay`.

## Co MetaTFT robi na żywo

Z ich [opisu](https://ghost.metatft.com/how-to-use-the-metatft-app) (2023, mógł się zmienić) i [strony aplikacji](https://metatft.overwolf.com/):

| Funkcja | Skąd możemy to mieć | Zasady Riot |
|---|---|---|
| Przypięta kompozycja na ekranie | już jest w `tft-lite-overlay` | w porządku |
| Podświetlenie jednostek z kompozycji w sklepie | ekran | szara strefa: podświetla stały plan, ale reaguje na sklep |
| Własna plansza na żywo, najlepsze przedmioty | plik (od startu walki) | dane w porządku, rada zależna od planszy nie |
| Ocena augmentów przy wyborze | ekran | procent wygranych nie, stała ocena z tier listy raczej tak |
| Kiedy ostatnio grałeś z danym rywalem | ekran | śledzenie rywali, raczej nie |
| Podgląd graczy w lobby | wymaga API Riot | nie w trakcie gry |
| Szansa na wygranie rundy | plansze obu stron | nie |
| Historia meczu runda po rundzie | plik + ekran | w porządku, analiza po grze jest wręcz zalecana |

Ich aplikacja ma reklamy i płatny Premium, który je usuwa i odblokowuje część funkcji. Ceny na tych stronach nie ma.

## Skąd oceny

| Źródło | Stan |
|---|---|
| TFTAcademy (augmenty, kompozycje) | [robots.txt](https://tftacademy.com/robots.txt) nie zabrania tych adresów; `tft-lite-overlay` już z nich korzysta |
| BunnyMuffins (kompozycje, tempo) | kompozycje są przepisane w `tft-lite-overlay/data/set19.json`; strona nie wpuszcza botów AI, więc nowe wpisy trzeba dodać ręcznie |
| MetaTFT (statystyki) | nie używamy, powód wyżej |

## Prototyp

Program w Ruście: jeden plik exe, zwykłe okienko Windows bez przeglądarki i silnika graficznego. Rysuje się tylko wtedy, gdy zmieni się wartość.

Sprawdzony w GitHub Actions na udawanym meczu: okno 1920x1080 z napisami w miejscach HUD i pliki w takim formacie, jaki opisują publiczne projekty. Zakresy to trzy przebiegi tego samego kodu. **To nie jest pomiar w prawdziwej grze.**

| Co | Wynik |
|---|---|
| Runda, poziom, XP, złoto, sklep | same się zmieniają, zwykle 0,7-0,9 s po zmianie na ekranie |
| HP i plansza | ok. 0,3 s po zapisie pliku |
| CPU, czekanie na grę | 0,00% jednego rdzenia |
| CPU, mecz, nic się nie zmienia | 0,3-0,5% |
| CPU, mecz, złoto co sekundę i sklep co 3 s | 1,8-2,6% |
| CPU, najgorszy przypadek: wszystko cały czas miga | 2,7-6,4% |
| RAM | 16-18 MB |

Złoto jest czytane co najmniej dwa razy w różnym powiększeniu i musi wyjść to samo. Na 666 obrazkach (0-110, sześć krojów i wielkości pisma) dało to 0 błędnych liczb i 1 nieodczytaną. Pojedynczy odczyt mylił się nawet 9 razy. Czcionki z gry w tej próbie nie było.

Czego prototyp jeszcze nie ma: augmentów, ławki, ocen i przypiętej kompozycji.

## Do sprawdzenia na PC z grą

1. Czy oba pliki powstają i jak często zmienia się `TFTEoGStats.json` w Tocker's Trials, Ranked i Double Up.
2. Czy wycinki ekranu trafiają w napisy przy Twojej wielkości HUD, także w rundach dwucyfrowych (3-10).
3. Ile CPU kosztuje śledzenie plików i wycinków na tym PC.
4. Ile CPU i RAM bierze MetaTFT, dla porównania (Menedżer zadań, w trakcie meczu).
