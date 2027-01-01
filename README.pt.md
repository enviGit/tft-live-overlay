# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

Um companheiro para Teamfight Tactics que acompanha a partida sozinho. Um único `.exe` nativo escrito em Rust: sem apertar teclas, sem anúncios, sem Overwolf e sem navegador embutido.

[English](README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · [Polski](README.pl.md) · **Português**

![Plano de uma composição no tabuleiro, dicas na loja e o painel](docs/plan.png)

![Três visuais do painel e o guia de uma composição](docs/panels.png)

<sub>Imagens do teste automático, que joga uma partida simulada sobre um fundo vazio.</sub>

## O que faz

- **Plano no tabuleiro** - onde fica cada campeão da sua composição e o que ele usa, pequeno o bastante para ver o tabuleiro. Some durante o combate e volta logo depois. O ídolo de Rock e os instrumentos de Beach Pop também aparecem, quando o guia os posiciona
- **Aprimoramentos** - uma nota de S a D embaixo de cada carta. Se for de uma característica que você não joga, isso aparece no lugar da nota
- **Escolha de itens** - notas embaixo das cartas de uma bigorna ou de um baú, com os campeões da sua composição que querem cada item
- **Aprimoramentos que movem campeões** - com Twin Guardians, Find Your Center ou Strange Duet, o plano no tabuleiro muda os lugares
- **Composições** - as características principais com a quantidade, itens, substitutos, emblemas, aprimoramentos, começo de jogo e o que muda em outras variantes. Fixe as favoritas com a estrela
- **Fim de jogo** - quem entra nos níveis 9 e 10 e quem substitui quem
- **Desbloqueios** - a regra de cada campeão bloqueado, seu progresso quando o tabuleiro mostra e quem colocar para conseguir. No caso do Smeech, também quem trocar por um combate
- **Encounter** - o que esta partida tem de especial, lido da tela. Em Tocker's Trials não existe, então lá o programa não pergunta
- **Team Planner** - o código da composição é copiado quando você a escolhe, pronto para colar no jogo
- **Double Up** - uma lista própria de composições, pela posição média nesse modo. Durante uma partida assim, as notas também seguem isso
- **Guias rápidos** - chances da loja, mãos do Twisted Fate, orbes, truques escondidos e histórico da partida, em abas e com imagens
- **Quatro visuais** - três que ficam sobre o jogo: Completo com todos os motivos, Compacto com os próximos três passos e o seu plano, ou uma Barra que só diz o próximo passo. Amplo é uma janela para um segundo monitor, com tudo lado a lado. A seta no canto recolhe o painel na barra e o abre de novo
- **Atualizações** - uma versão nova se instala sozinha e abre na próxima vez

Inglês, alemão, espanhol, francês, italiano, polonês e português do Brasil. Feito para Tocker's Trials, ranqueadas e Double Up.

### Desligado no começo

A Riot não permite que outros programas aconselhem conforme o estado da partida nem que mostrem os adversários. Estas funções fazem isso, então ficam desligadas até você ligá-las nas configurações, por sua conta e risco.

**Dicas**

- **O que vem primeiro** - o painel ordena as dicas pelo que não pode esperar: uma escolha aberta, depois loja, tabuleiro, itens e ouro. O primeiro passo fica em destaque, e o que tem tempo fica abaixo. Durante um combate, as trocas no tabuleiro esperam o fim, e antes de um carrossel os componentes sobem
- **Loja** - uma etiqueta sobre as cartas que valem a compra, com o motivo: no plano, par, estrela, desbloqueia alguém
- **Itens** - o que montar e para quem, várias opções boas quando a melhor não dá e qual componente procurar. Reduzir cura, armadura ou resistência mágica não é sugerido duas vezes. Também aponta itens no campeão errado, e um removedor de item do seu banco vem antes da venda
- **Artefatos, itens radiantes e emblemas** - quem deve receber o que está no seu banco, conforme as partidas com isso terminaram. Um emblema também pode liberar um lugar: o painel diz quem não é mais necessário e quem é melhor
- **Tabuleiro** - quem do banco ou da loja o deixaria melhor: para o próximo nível de uma característica, para o plano ou como custo 5 no fim do jogo
- **Ouro** - quando subir de nível, quando e por quem rolar, até três campeões de uma vez, e a chance da próxima cópia e de todas as que faltam
- **Três estrelas de um campeão de 4 ou 5 de ouro** - quantas cópias faltam, quantas os outros têm e a chance com todo o seu ouro. Contra outros, só quando quase todo o lobby está no nível 7 ou 8
- **Composições que combinam** - por campeões, itens, artefatos, emblemas e encounter, com um plano B
- **Aprimoramentos e escolha de itens** - a melhor escolha para a sua composição. Com Pandora's Items, aprimoramentos que dão itens contam mais, e o painel diz qual componente guardar

**Adversários e chance**

- A chance de vencer cada adversário, o que ele joga, com retratos e estrelas, AD ou AP, e quem está com os seus campeões
- Um aviso quando alguém está perto de três estrelas em um campeão de 4 ou 5 de ouro, e quantas cópias você precisa segurar para impedir

**Quem está no lobby**

- Elo, posição média e últimas posições, carries favoritos com retratos, one-tricks e a posição deles com esse campeão, tudo no início da partida, e quem deve querer os seus campeões. Para isso, os nomes dos outros jogadores vão para o [tactics.tools](https://tactics.tools/), que tem os perfis públicos deles

## Bem leve

| | Um núcleo da CPU | |
|---|---|---|
| Esperando o jogo | 0,01% | |
| Parte calma de uma partida | 0,7% | |
| Ouro e loja mudam o tempo todo | 3,0% | |
| A tela inteira pisca | 11% | |
| Memória | | 63 MB |
| Download | | 1,4 MB |

Medido no teste automático em uma máquina do GitHub, em 1920x1080. O programa olha poucas partes pequenas da tela e só lê uma depois que ela muda. Animações, transparência e transições podem ser desligadas uma a uma.

## Primeiros passos

1. Baixe `TFT-Live.zip` em [Releases](https://github.com/enviGit/tft-live-overlay/releases) e extraia.
2. Deixe o jogo em **janela sem borda**.
3. Abra `TFT Live.exe`. Ele não é assinado, então o Windows pode avisar. Deixe-o em uma pasta só dele: configurações, imagens e atualizações ficam ali.
4. Escolha uma composição no painel e jogue. Arraste o painel pela parte de cima para onde quiser: o programa lê o jogo que está atrás dele.

Precisa do Windows 10 ou 11 de 64 bits; para ler atrás do painel, versão 2004 ou mais nova. Imagens e composições são baixadas na primeira vez. As atualizações vêm das versões deste repositório e podem ser desligadas. O português é escolhido nas configurações.

**F8** esconde e mostra tudo.

O programa usa a tecla de venda dos atalhos do jogo, por isso percebe as vendas na hora. Você também pode escolhê-la nas configurações. Ele só olha para essa tecla, durante a partida.

## Situação

É uma versão inicial. Foi testada em partidas gravadas e em uma partida simulada; os testes em partidas reais estão só começando. Se algo estiver errado, abra uma issue com uma captura de tela. Com “Visível em capturas de tela” nas configurações, o painel aparece nela.

Um `?` quer dizer que um valor não pôde ser lido. Os encounters só são reconhecidos com o jogo em inglês ou polonês; em outros idiomas, escolha o seu na lista. As dicas dos guias ficam no idioma da fonte, quase sempre inglês.

## Como funciona

O programa lê três arquivos que o próprio cliente do TFT escreve, a sua região nas configurações do cliente da Riot e poucas partes pequenas da tela. Ele não mexe na memória do jogo, não injeta nada, não intercepta a rede e não envia comandos ao jogo. Não coleta nada: nem relatórios, nem estatísticas, nem contas. Nada de uma partida sai do seu computador, a não ser os nomes dos outros se você ativar o lobby. Os detalhes, em inglês: [How it works](docs/how-it-works.md).

## Compilar

Precisa do Rust e das ferramentas de build do MSVC.

```sh
cargo build --release
cargo test
```

Para adicionar um idioma, copie um arquivo de [data/lang](data/lang), traduza e adicione uma linha a `LANGUAGES` em `src/lang.rs`. `python tools/check_texts.py` mostra o que falta.

## Licença e aviso

O código está sob a [licença MIT](LICENSE). Nomes, imagens e números do jogo e as dicas dos guias são de outros, e a licença não os inclui: [o que é de outros](THIRD-PARTY.md) (em inglês).

Projeto de fã, não oficial. Também não é afiliado, aprovado nem patrocinado pelas fontes dos dados que usa.

TFT Live isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
