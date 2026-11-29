<p align="center"><img src="docs/assets/squirrel.png" width="140" alt="A red squirrel holding an acorn"></p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>An ultra-lightweight CLI to manage AI agent skills, track their origins, and keep them up to date.</strong><br>
Codex · Claude Code · OpenCode</p>
<p align="center">
  <strong>English</strong> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="docs/i18n/README.zh-TW.md">繁體中文</a> ·
  <a href="docs/i18n/README.ja.md">日本語</a> ·
  <a href="docs/i18n/README.ko.md">한국어</a> ·
  <a href="docs/i18n/README.de.md">Deutsch</a> ·
  <a href="docs/i18n/README.fr.md">Français</a> ·
  <a href="docs/i18n/README.pl.md">Polski</a> ·
  <a href="docs/i18n/README.pt-BR.md">Português (Brasil)</a> ·
  <a href="docs/i18n/README.uk.md">Українська</a> ·
  <a href="docs/i18n/README.ru.md">Русский</a>
</p>

## Features

- **Browse by agent.** Search the local `~/.agents/skills` directory and the skill directories for Codex, Claude Code, Pi, and other agents.
- **Collection matching** · When Squirrel identifies a skill from a collection, it checks the other skills in that repository against your installations and links each match to its own subdirectory.
- **Updates by skill** · Check whether a skill’s own files have changed. Select individual updates or apply them across all agents at once.

![Squirrel main menu with List, Install, Update, Consolidate, and Remove](docs/assets/squ-home.png)

## Quick start

Squirrel supports macOS, Linux, and Windows 10/11 on x64 and ARM64.

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
brew install jierqiu1204-star/squirrel/squ
```

### curl

Run in Bash or Zsh. The script verifies the release archive with SHA-256 and installs `squ` to `~/.local/bin`.

```sh
set -o pipefail
curl -fsSL https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.sh | sh
```

### Windows PowerShell

The script selects the package for your architecture, verifies its SHA-256 digest, and installs `squ` for the current Windows user.

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing 'https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.ps1')))
```

Open a new PowerShell or Command Prompt window and run `squ`.

### Install with an AI agent

> Read <https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/llms.txt> and install Squirrel CLI on this machine. Verify the installation with `squ --version`.

## Using squ

Run `squ` to open the menu. Use the arrow keys or `1`–`5` to choose an action, then press `Enter`. Press `Esc` to go back or `Q` to quit from the main menu. Screenshots and shortcuts below reflect the current `main` branch.

| Menu | What you can do |
| --- | --- |
| 1. `List` | Browse by agent, press `/` to search by name, and press `Enter` on a skill to view its path and origin. Press `C` then `O` to enter a new URL or type `local` to stop tracking the skill. |
| 2. `Install` | Move a local skill into `~/.agents/skills/` or install one from a GitHub or Gitee URL. If Claude Code is installed, you can also choose its directory when installing from a URL. |
| 3. `Update` | Press `Space` to select updates and `Enter` to apply them. Press `A` to update all skills with available updates across all directories, even when the list is filtered. |
| 4. `Consolidate` | Move selected skills to `~/.agents/skills/`. Squirrel copies Claude Code skills so the originals remain available to Claude. |
| 5. `Remove` | Press `Space` to select installations. Press `Enter` to review their paths and affected links, then `Enter` to confirm. |

In `Update`, `Consolidate`, and `Remove`, press `/` to filter by name, `Tab` to switch between skills and directories, or `Q` to cancel.

![List groups showing shared, Codex, Claude Code, OpenCode, and Pi skill directories](docs/assets/squ-list.png)

<details>
<summary>Consolidate skills</summary>

![Consolidate view with skills marked to move or copy into the shared directory](docs/assets/squ-consolidate.png)

</details>

## Origin tracking

1. **Read installation records.** Squirrel checks installation locks, local Git metadata, and the source saved by `gh skill install`. It can verify a recorded path, manifest, or directory tree on GitHub.
2. **Find candidates.** When it needs more information, Squirrel looks up the Git blob hash of `SKILL.md` in the hosted [GitSkills index](https://jierqiu1204-star.github.io/squirrel-index/). It also checks an LF version of the hash for files that use CRLF. If the index cannot confirm an origin, Squirrel searches GitHub by the installation name and the name declared in the manifest.
3. **Verify the match.** Squirrel checks the candidate's current tree and uses Git history when needed. A content match must point to one installable path. Squirrel uses GitHub stars to rank candidates and can reuse a verified collection to match other local skills.

`List` shows each skill's origin, search stage, or saved error. When you see `F Issues` on the main menu or in `List`, press `F` to see unresolved skills and `Enter` for details. Press `R` to retry unresolved skills or retry one from its details. `System skill` identifies a recognized system skill. In the details, `L` marks an untracked skill as `Local skill` or clears that mark.

<details>
<summary>Search options and local state</summary>

Public GitHub searches can run anonymously. Squirrel accepts `GH_TOKEN` or `GITHUB_TOKEN` and can use an already signed-in `gh` when a request requires authentication. It runs up to two origin searches at once, or three when code search is available. Each lookup has up to 60 seconds once it starts. Background collection history has a separate 30-second budget.

The index uses the July 2026 [GitSkills snapshot](https://huggingface.co/datasets/mvaccargiu/gitskills) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Shard requests send hash prefixes. The manifest, full hash, and GitHub credentials stay on the local machine during index lookup.

Squirrel uses proxy settings from `HTTPS_PROXY` or `ALL_PROXY`, or an enabled Windows static proxy. It respects `NO_PROXY` and saves lookup results and update baselines in `~/.local/state/squirrel/origins.json`. Set `SQUIRREL_HOME` to an existing directory to use a separate inventory.

</details>
