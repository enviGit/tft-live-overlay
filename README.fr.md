# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

Un compagnon pour Teamfight Tactics qui suit la partie tout seul. Un seul `.exe` natif écrit en Rust : aucune touche à presser, pas de pub, pas d'Overwolf, pas de navigateur intégré.

[English](README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · **Français** · [Italiano](README.it.md) · [Polski](README.pl.md) · [Português](README.pt.md)

![Plan d'une composition sur le plateau, conseils dans la boutique et le panneau](docs/plan.png)

![Trois affichages du panneau et le guide d'une composition](docs/panels.png)

<sub>Images du test automatique, qui joue une partie simulée sur un fond vide.</sub>

## Fonctions

- **Plan sur le plateau** - où placer chaque champion de votre composition et ce qu'il porte, en petit pour laisser voir le plateau. Il disparaît pendant le combat et revient juste après. L'idole de Rock et les instruments de Beach Pop y sont aussi, quand le guide les place
- **Optimisations** - une note de S à D sous chaque carte. Si l'optimisation concerne un trait que vous ne jouez pas, c'est écrit à la place
- **Choix d'objets** - des notes sous les cartes d'une enclume ou d'un coffre, avec les champions de votre composition qui veulent chaque objet
- **Optimisations qui déplacent des champions** - avec Twin Guardians, Find Your Center ou Strange Duet, le plan sur le plateau change les places
- **Compositions** - les traits principaux avec leur nombre, objets, remplacements, emblèmes, optimisations, début de partie et ce que changent les autres variantes. L'étoile épingle vos favorites
- **Fin de partie** - qui arrive aux niveaux 9 et 10 et qui remplace qui
- **Déblocages** - la règle de chaque champion verrouillé, votre progression quand le plateau la montre et qui aligner pour y arriver. Pour Smeech, aussi qui échanger le temps d'un combat
- **Encounter** - ce que cette partie a de spécial, lu à l'écran. Il n'y en a pas dans Tocker's Trials, le programme ne pose donc pas la question
- **Team Planner** - le code de la composition est copié dès que vous la choisissez, prêt à coller dans le jeu
- **Double Up** - une liste de compositions à part, selon la place moyenne dans ce mode. Pendant une telle partie, les notes la suivent aussi
- **Antisèches** - chances de la boutique, mains de Twisted Fate, orbes, astuces cachées et historique de la partie, en onglets et en images
- **Quatre affichages** - trois qui se placent sur le jeu : Complet avec toutes les raisons, Compact avec les trois prochaines étapes et votre plan, ou une Barre qui ne donne que la prochaine étape. Large est une fenêtre pour un second écran, avec tout côte à côte. La flèche dans le coin replie le panneau en barre et le rouvre
- **Mises à jour** - une nouvelle version s'installe seule et démarre la fois suivante

Anglais, allemand, espagnol, français, italien, polonais et portugais du Brésil. Fait pour Tocker's Trials, les parties classées et Double Up.

### Désactivé au départ

Riot n'autorise pas d'autres programmes à conseiller selon l'état de la partie ni à montrer les adversaires. Ces fonctions le font : elles restent donc désactivées tant que vous ne les activez pas dans les réglages, à vos risques.

**Conseils**

- **Ce qui passe d'abord** - le panneau trie ses conseils selon ce qui ne peut pas attendre : un choix ouvert, puis la boutique, le plateau, les objets et l'or. La première étape ressort, et ce qui a le temps reste en bas. Pendant un combat, les changements sur le plateau attendent la fin, et les composants remontent avant un carrousel
- **Boutique** - une étiquette au-dessus des cartes à acheter, avec la raison : dans le plan, paire, étoile, débloque quelqu'un
- **Objets** - quoi fabriquer et pour qui, plusieurs bons objets quand le meilleur est hors de portée, et le composant à chercher. La réduction des soins, de l'armure ou de la résistance magique n'est pas conseillée deux fois. Les objets portés par le mauvais champion sont signalés aussi, et un suppresseur d'objet de votre banc passe avant la vente
- **Artéfacts, objets radieux et emblèmes** - à qui donner ce qui attend sur votre banc. Un emblème peut aussi libérer une place : le panneau dit qui n'est plus nécessaire et qui est meilleur
- **Plateau** - qui, sur le banc ou dans la boutique, le rendrait meilleur : pour le palier suivant d'un trait, pour le plan ou comme champion à 5 PO en fin de partie
- **PO** - quand monter de niveau, quand et pour qui relancer, jusqu'à trois champions à la fois, et la chance d'avoir la prochaine copie et toutes celles qui manquent
- **Trois étoiles d'un champion à 4 ou 5 PO** - combien de copies manquent, combien les autres en ont et la chance avec tout votre or. Contre d'autres joueurs, seulement quand presque tout le lobby est au niveau 7 ou 8
- **Compositions adaptées** - selon vos champions, objets, artéfacts, emblèmes et l'encounter, avec un plan B
- **Optimisations et choix d'objets** - le meilleur choix pour votre composition. Avec Pandora's Items, les optimisations qui donnent des objets comptent plus, et le panneau nomme le composant à garder

**Adversaires et chances**

- La chance de battre chaque adversaire, ce qu'il joue, avec portraits et étoiles, AD ou AP, et qui détient vos champions
- Un avertissement quand quelqu'un est proche des trois étoiles sur un champion à 4 ou 5 PO, et combien de copies garder pour l'en empêcher

**Qui est dans le lobby**

- Rang, place moyenne et dernières places, carrys préférés avec portraits, one-tricks et leur place avec ce champion, le tout au début de la partie, et qui voudra sans doute vos champions. Pour cela, les noms des autres joueurs vont à [tactics.tools](https://tactics.tools/), qui a leurs profils publics

## Très léger

| | Un cœur du processeur | |
|---|---|---|
| En attente du jeu | 0,01 % | |
| Moment calme d'une partie | 2,3 % | |
| Les PO et la boutique changent sans arrêt | 3,7 % | |
| Tout l'écran clignote | 11 % | |
| Mémoire | | 48 Mo |
| Téléchargement | | 1,4 Mo |

Mesuré par le test automatique sur une machine de GitHub, en 1920x1080. Le programme regarde quelques petites zones de l'écran et n'en lit une qu'après un changement. Animations, transparence et transitions se désactivent séparément.

## Pour commencer

1. Téléchargez `TFT-Live.zip` depuis [Releases](https://github.com/enviGit/tft-live-overlay/releases) et décompressez-le.
2. Réglez le jeu en **fenêtré sans bordure**.
3. Lancez `TFT Live.exe`. Il n'est pas signé, Windows peut donc vous avertir. Gardez-le dans son propre dossier : réglages, images et mises à jour y sont rangés.
4. Choisissez une composition dans le panneau et jouez. Tirez le panneau par sa partie supérieure où vous voulez : le programme lit le jeu derrière lui.

Nécessite Windows 10 ou 11 en 64 bits ; pour lire derrière le panneau, la version 2004 ou plus récente. Images et compositions sont téléchargées au premier lancement. Les mises à jour viennent des versions de ce dépôt et peuvent être désactivées. Le français se choisit dans les réglages.

**F8** cache et montre tout.

Le programme reprend la touche de vente des raccourcis du jeu et voit donc les ventes aussitôt. Vous pouvez aussi la choisir dans les réglages. Il ne regarde que cette touche, pendant la partie.

## État

C'est une version précoce. Elle a été vérifiée sur des parties enregistrées et une partie simulée ; les essais en partie réelle commencent à peine. Si quelque chose ne va pas, ouvrez une issue avec une capture d'écran. L'option « Visible sur les captures d'écran » des réglages y fait apparaître le panneau.

Un `?` signifie qu'une valeur n'a pas pu être lue. Les encounters ne sont reconnus que dans le jeu en anglais ou en polonais ; sinon, choisissez le vôtre dans la liste. Les conseils des guides restent dans la langue de leur source, le plus souvent l'anglais.

## Comment ça marche

Le programme lit trois fichiers que le client de TFT écrit lui-même, votre région dans les réglages du client Riot et quelques petites zones de l'écran. Il ne touche pas à la mémoire du jeu, n'injecte rien, n'intercepte pas le réseau et n'envoie aucune action au jeu. Il ne collecte rien : ni rapport, ni statistique, ni compte. Rien sur une partie ne quitte votre ordinateur, sauf les noms des autres si vous activez le lobby. Les détails, en anglais : [How it works](docs/how-it-works.md).

## Compiler

Nécessite Rust et les outils de build MSVC.

```sh
cargo build --release
cargo test
```

Pour ajouter une langue, copiez un fichier de [data/lang](data/lang), traduisez-le et ajoutez une ligne à `LANGUAGES` dans `src/lang.rs`. `python tools/check_texts.py` indique ce qui manque.

## Licence et mention

Le code est sous [licence MIT](LICENSE). Les noms, images et chiffres du jeu et les conseils des guides appartiennent à d'autres et n'en font pas partie : [ce qui appartient à d'autres](THIRD-PARTY.md) (en anglais).

Projet de fan non officiel. Il n'est pas non plus affilié aux sources de ses données, ni approuvé ou sponsorisé par elles.

TFT Live isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
