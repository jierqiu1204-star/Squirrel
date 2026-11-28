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

- **One inventory** · See the shared `~/.agents/skills/` directory first, then the skills installed for Codex, Claude Code, OpenCode, and other agents on this machine.
- **Collection matching** · When Squirrel identifies a skill from a collection, it checks the other skills in that repository against your installations and links each match to its own subdirectory.
- **Updates by skill** · Check whether a skill’s own files have changed. Select individual updates or apply them across all agents at once.

## Quick start

Homebrew and curl support macOS and Linux on ARM64 and x64. PowerShell installs the native version on Windows 10/11. The repository is private. Sign in once with `gh auth login --hostname github.com` using an account with read access.

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
```

If Git needs credentials for the private tap, run `gh auth setup-git --hostname github.com` once.

### curl

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

In Bash or Zsh, the installer verifies the archive with SHA-256 and installs `squ` in `~/.local/bin`. You can run `~/.local/bin/squ` directly.

### Windows PowerShell

Install the GitHub CLI and sign in as shown above. Run this command in PowerShell to select the x64 or ARM64 package, verify its SHA-256 digest, and install `squ` for your user account. [GitHub CLI](https://cli.github.com/)

```powershell
& { $script = gh api --hostname github.com -H 'Accept: application/vnd.github.raw+json' repos/jierqiu1204-star/Squirrel/contents/install.ps1; if ($LASTEXITCODE -ne 0 -or -not $script) { throw 'Could not download the Squirrel installer.' }; & ([scriptblock]::Create(($script -join [Environment]::NewLine))) }
```

Open a new PowerShell or Command Prompt window and run `squ`.

### Install with an AI agent

> Use my GitHub login to read [llms.txt](llms.txt) in `jierqiu1204-star/Squirrel`. Install the Squirrel CLI for this machine and verify it with `squ --version`.

## Using squ

Run `squ` to open the menu. Choose an action with the arrow keys or `1`–`5`, then press `Enter`. `Esc` goes back and `Q` quits from the home screen.

| Menu | What you can do |
| --- | --- |
| 1. `List` | Search with `/` and open a skill with `Enter` to see its path and origin. Press `C` then `O` to change its origin. |
| 2. `Install` | Move a local skill into the shared directory or install from a GitHub or Gitee URL. If Claude Code is installed, you can choose its directory for a remote skill. |
| 3. `Update` | Press `Space` to select updates and `Enter` to apply them. `A` updates every eligible skill across all directories, even from a filtered view. |
| 4. `Consolidate` | Move selected skills to `~/.agents/skills/`. Claude Code skills are copied so the originals stay available to Claude. |
| 5. `Remove` | Select installations with `Space`. Press `Enter` to review paths and affected links, then `Enter` again to remove them. |

In the three multi-select views, `/` filters by name and `Tab` switches between all skills and the directory list.

## Origin tracking

Squirrel checks installation records and local Git metadata first. For unresolved skills, it searches GitHub using both the directory name and the name declared in `SKILL.md`. The local manifest stays on your machine. Squirrel compares its contents against the repository’s current tree and history, and prefers the most-starred repository among verified matches.

`System skill` identifies a bundled or recognized system skill. In a skill’s details, `L` marks it as `Local skill` or clears that mark. `No tracked origin` means a match is still pending or unverified. Press `R` in its details to retry.

<details>
<summary>Search limits and local state</summary>

Up to two searches run at once without a GitHub token, or up to three with one. Each has 30 seconds to check up to three local hints and five distinct index candidates. Once 15 seconds have elapsed and the index has returned candidates, the remaining time goes to verification. Collection history gets a separate 30 seconds. Misses and interrupted searches are saved across restarts.

Verification requires identical `SKILL.md` contents at a unique installable path. Known star counts rank ahead of unknown counts. Ties use the repository’s full name in alphabetical order. A later verified collection can improve an automatic match. Explicit Gitee sources accept `GITEE_TOKEN`. To try an isolated inventory, point `SQUIRREL_HOME` at an existing directory.

Set `GH_TOKEN` or `GITHUB_TOKEN` to include GitHub code search. Git can verify a candidate when the API returns HTTP 403. Manually chosen origins stay pinned. Origins and update baselines are stored in `~/.local/state/squirrel/origins.json`.

</details>

[Release notes](https://github.com/jierqiu1204-star/Squirrel/releases) · [Product specification (Simplified Chinese)](openspec/specs/skill-manager/spec.md) · [Terminal design inspired by Mole](https://github.com/tw93/Mole)
