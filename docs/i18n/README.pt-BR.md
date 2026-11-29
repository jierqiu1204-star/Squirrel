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

- **Inventário por agente** · Veja primeiro o diretório compartilhado `~/.agents/skills/` e depois as skills instaladas para Codex, Claude Code, OpenCode e outros agentes nesta máquina.
- **Reconhecimento de coleções** · Ao identificar uma skill de uma coleção, o Squirrel compara as demais skills do repositório com as instalações locais. Cada correspondência aponta para o subdiretório correto.
- **Atualizações por skill** · A verificação considera as mudanças nos arquivos da própria skill. Você pode escolher quais atualizar ou aplicar as atualizações de todos os agentes de uma vez.

## Início rápido

Homebrew e curl funcionam no macOS e no Linux, em ARM64 e x64. No Windows 10/11, [instale o Squirrel com o PowerShell](../../README.md#windows-powershell). O repositório é privado. Execute `gh auth login --hostname github.com` uma vez com uma conta que tenha acesso de leitura.

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
```

Se o Git pedir credenciais ao adicionar o tap privado, execute `gh auth setup-git --hostname github.com` uma vez.

### curl

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

Execute no Bash ou no Zsh. O instalador verifica a soma SHA-256 do arquivo e instala o `squ` em `~/.local/bin`. Para abrir o programa diretamente, execute `~/.local/bin/squ`.

### Peça a um agente de IA para instalar

> Use minha sessão do GitHub para ler o arquivo [llms.txt](../../llms.txt) no repositório `jierqiu1204-star/Squirrel`. Instale a CLI do Squirrel nesta máquina e confirme a instalação com `squ --version`.

## Como usar

Execute `squ` para abrir o menu. Selecione uma ação com as setas ou as teclas de `1` a `5` e pressione `Enter`. `Esc` volta à tela anterior e `Q` encerra o programa na tela inicial.

| Menu | O que fazer |
| --- | --- |
| 1. `List` | Pressione `/` para pesquisar e `Enter` para ver o caminho e a origem da skill. Pressione `C` e depois `O` para alterar a origem. |
| 2. `Install` | Mova uma skill local para o diretório compartilhado ou instale a partir de uma URL do GitHub ou Gitee. Se o Claude Code estiver instalado, você também pode usar o diretório dele como destino da URL. |
| 3. `Update` | Marque as atualizações com a barra de espaço e aplique com `Enter`. Mesmo em uma lista filtrada, `A` atualiza todas as skills com mudanças em todos os diretórios. |
| 4. `Consolidate` | Mova as skills selecionadas para `~/.agents/skills/`. As skills do Claude Code são copiadas para que o Claude continue usando os originais. |
| 5. `Remove` | Marque as instalações com a barra de espaço. Pressione `Enter` para revisar os caminhos e os links afetados e `Enter` novamente para remover. |

Nas três telas de seleção múltipla, `/` filtra por nome e `Tab` alterna entre todas as skills e a lista de diretórios.

## Rastreamento de origens

O Squirrel consulta primeiro os registros de instalação e os metadados locais do Git. Se a origem continuar desconhecida, ele pesquisa no GitHub tanto pelo nome do diretório quanto pelo nome declarado em `SKILL.md`. O manifesto permanece na máquina, onde é comparado com as versões atuais e anteriores do repositório. Entre as correspondências verificadas, tem preferência o repositório com mais estrelas.

`System skill` indica uma skill de sistema reconhecida. Nos detalhes, `L` marca uma skill de sua autoria como `Local skill` ou remove essa marca. `No tracked origin` indica que a busca está em andamento ou que a origem ainda não foi confirmada. Pressione `R` nos detalhes para tentar novamente.

<details>
<summary>Limites da busca e dados locais</summary>

O Squirrel faz até duas buscas anônimas ao mesmo tempo e até três com um token do GitHub. Cada uma tem 60 segundos para verificar até três pistas locais e cinco candidatos distintos do índice. Depois de 15 segundos, se o índice já tiver retornado candidatos, o tempo restante é usado para verificá-los. O histórico de uma coleção tem mais 30 segundos. Buscas interrompidas ou sem resultado ficam registradas entre sessões.

A verificação exige conteúdo idêntico em `SKILL.md` e um único caminho de instalação correspondente. Contagens de estrelas conhecidas têm prioridade, e empates são resolvidos pela ordem alfabética do nome completo do repositório. Uma coleção verificada depois pode substituir uma associação automática. Origens explícitas do Gitee aceitam `GITEE_TOKEN`. Para testar com um inventário separado, aponte `SQUIRREL_HOME` para um diretório existente.

Defina `GH_TOKEN` ou `GITHUB_TOKEN` para incluir a busca de código do GitHub. Quando a API retorna HTTP 403, o Git pode verificar um candidato conhecido. Origens definidas manualmente são preservadas. As origens e as referências usadas nas atualizações ficam em `~/.local/state/squirrel/origins.json`.

</details>

[Notas de versão](https://github.com/jierqiu1204-star/Squirrel/releases) · [Especificação do produto (chinês simplificado)](../../openspec/specs/skill-manager/spec.md) · [Interface de terminal inspirada no Mole](https://github.com/tw93/Mole)
