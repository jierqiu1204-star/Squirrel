<p align="center"><img src="../assets/squirrel.png" width="140" alt="Um esquilo-vermelho segurando uma bolota"></p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>Uma CLI leve para gerenciar as skills dos seus agentes de IA, rastrear suas origens e mantê-las atualizadas.</strong><br>
Codex · Claude Code · OpenCode</p>
<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="../../README.zh-CN.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.pl.md">Polski</a> ·
  <strong>Português (Brasil)</strong> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.ru.md">Русский</a>
</p>

## Recursos

- **Inventário por agente.** Pesquise em `~/.agents/skills` e nos diretórios de skills do Codex, Claude Code, Pi e outros agentes locais.
- **Reconhecimento de coleções** · Ao identificar uma skill de uma coleção, o Squirrel compara as demais skills do repositório com as instalações locais. Cada correspondência aponta para o subdiretório correto.
- **Atualizações por skill** · A verificação considera as mudanças nos arquivos da própria skill. Você pode escolher quais atualizar ou aplicar as atualizações de todos os agentes de uma vez.

![Menu principal do Squirrel](../assets/squ-home.png)

## Início rápido

O Squirrel é compatível com macOS, Linux e Windows 10/11 em x64 e ARM64.

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
brew install jierqiu1204-star/squirrel/squ
```

### curl

```sh
set -o pipefail
curl -fsSL https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.sh | sh
```

Execute no Bash ou no Zsh. O instalador verifica a soma SHA-256 do arquivo e instala o `squ` em `~/.local/bin`. Para abrir o programa diretamente, execute `~/.local/bin/squ`.

### Windows PowerShell

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing 'https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.ps1')))
```

Depois da instalação, abra uma nova janela do PowerShell ou do Prompt de Comando e execute `squ`.

### Peça a um agente de IA para instalar

> Leia <https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/llms.txt> e instale a CLI do Squirrel nesta máquina. Confirme a instalação com `squ --version`.

## Como usar

Execute `squ` para abrir o menu. Selecione uma ação com as setas ou as teclas de `1` a `5` e pressione `Enter`. `Esc` volta à tela anterior e `Q` encerra o programa na tela inicial. As imagens e os atalhos correspondem à versão atual da branch `main`.

| Menu | O que fazer |
| --- | --- |
| 1. `List` | Navegue pelas skills por agente. Pressione `/` para buscar por nome e `Enter` para ver o caminho e a origem. Pressione `C` e depois `O` para informar uma URL ou digitar `local`. |
| 2. `Install` | Mova uma skill local para o diretório compartilhado ou instale a partir de uma URL do GitHub ou Gitee. Se o Claude Code estiver instalado, você também pode usar o diretório dele como destino da URL. |
| 3. `Update` | Marque as atualizações com a barra de espaço e aplique com `Enter`. Mesmo em uma lista filtrada, `A` atualiza todas as skills com mudanças em todos os diretórios. |
| 4. `Consolidate` | Mova as skills selecionadas para `~/.agents/skills/`. As skills do Claude Code são copiadas para que o Claude continue usando os originais. |
| 5. `Remove` | Marque as instalações com a barra de espaço. Pressione `Enter` para revisar os caminhos e os links afetados e `Enter` novamente para remover. |

Nas três telas de seleção múltipla, `/` filtra por nome e `Tab` alterna entre todas as skills e a lista de diretórios.

![Diretórios e contagem de skills por agente](../assets/squ-list.png)

## Rastreamento de origens

O Squirrel verifica registros de instalação e informações do Git local. Quando a origem ainda é desconhecida, consulta o hash de `SKILL.md` no [índice GitSkills](https://jierqiu1204-star.github.io/squirrel-index/) e, se necessário, busca os nomes das skills no GitHub. Ele verifica a árvore atual ou o histórico do Git. Uma correspondência por conteúdo deve identificar um único caminho instalável.

A lista mostra a origem, a etapa da busca ou o erro. Quando aparecer `F Issues`, pressione `F` para ver os casos pendentes, `Enter` para abrir os detalhes ou `R` para repetir a busca. Nos detalhes, use `L` para marcar como local uma skill de origem indefinida ou remover essa marcação.

O Squirrel faz até duas buscas em paralelo, ou até três quando a busca de código do GitHub está disponível. Cada busca tem até 60 segundos a partir do início, com mais 30 segundos separados para o histórico de uma coleção. Consultas autenticadas podem usar `GH_TOKEN`, `GITHUB_TOKEN` ou uma sessão ativa do `gh`.
