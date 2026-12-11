# Temenanki Online

MMO de mundo aberto: o **Enki OWG** gera os mundos (projeto separado, só a
biblioteca), o **Temenanki server** transmite o mundo para os clientes, e o
**cliente do jogo é do Temenanki**. O visualizador Rust do Enki e o launcher
Java são ferramentas de teste; o projeto Godot fica para os modelos 3D da
equipe.

## Estrutura

```
server/      Temenanki server (Rust): carrega um .bin do Enki e transmite
             o mundo em chunks por TCP (protocolo binário v1)
launcher/    ServerLauncher (Java/Swing): escolhe mundo, porta e chunk,
             inicia/para o servidor e mostra o log
project.godot  projeto Godot (modelos 3D, trabalho da equipe)
```

## Rodar

Pré-requisitos: Rust, Java 17+ e o [Enki](../enki) ao lado (o servidor usa a
biblioteca do Enki por caminho).

```bash
# 1. o servidor
cd server
cargo run --release -- --world-file ../enki/cache/world_....bin --port 7777

# 2. o cliente do jogo (por enquanto, o visualizador do Enki como teste)
cd ../enki
cargo run --release -- run --connect 127.0.0.1:7777 --radius 2 --walk

# ou o launcher do servidor
cd ../temenanki/launcher
javac -d out *.java && java -cp out ServerLauncher
```

O mundo inteiro nunca vai de uma vez: o cliente pede só os chunks ao redor do
jogador (passo = LOD) e recebe também os props de natureza/animais de cada área.

## Protocolo (v1)

TCP, little-endian:

- cliente → servidor: `HELLO` (`b"TMNK"` + versão), `REQ` (cx, cz, passo), `QUIT`
- servidor → cliente: `WORLD` (grade, tamanho, mar, chunk, spawn), `CHUNK`
  (altura, água, rio, cor, máscara), `PROPS` (espécie, posição, escala, rotação), `ERR`

Detalhes completos em `server/src/main.rs`.

## Licença

AGPL v3 (ver `LICENSE`). O gerador de mundos é o
[Enki OWG](https://github.com/Project-Enuma-Elish-PEE/Enki-Open-WorldGenerator).
