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

Squirrel reads the skills installer’s lock files, local Git metadata, and the source recorded by `gh skill install` in `SKILL.md`. For a detached copy, it verifies the recorded path and manifest or the directory tree SHA on GitHub. If it still needs candidates, it queries the hosted GitSkills shards with the Git blob hash of the original bytes and, for CRLF files, a second hash with LF line endings. The manifest stays on your machine. Squirrel checks higher-starred candidates first and can also search by directory name and declared skill name.

`System skill` identifies a bundled or recognized system skill. In a skill’s details, `L` marks it as `Local skill` or clears that mark. The skill list shows queued lookups, the active stage, and the reason an origin remains unverified. The home and list screens count unresolved results by cause. Press `F` to see affected installations together. Selecting a row shows the saved error. Press `R` to retry unresolved lookups, or retry one skill from its details.

<details>
<summary>Search limits and local state</summary>

Up to two searches run concurrently by default, or three when GitHub code search is available. The 60-second budget for a skill starts when a worker takes it from the queue and includes network waits. Background collection history has a separate 30-second budget. Both completed searches with no match and interrupted searches are saved across restarts. A timeout preserves the last observed error and the stage reached at the deadline when available.

For a content match, the manifest must match one of the two fingerprints at the recorded path or at a unique installable path in the current tree or its history. A `gh` installation can also match its recorded directory tree SHA. Verified installation records take priority. Among content matches, known star counts rank ahead of unknown counts, with ties broken by repository name. A later verified collection can improve an automatic match. Explicit Gitee sources accept `GITEE_TOKEN`. To try an isolated inventory, point `SQUIRREL_HOME` at an existing directory.

Public GitHub requests can run anonymously. Squirrel honors `GH_TOKEN` and `GITHUB_TOKEN`. When authentication is needed, including for code search or an exhausted anonymous quota, it can call an already signed-in `gh api` directly. Git can also supply a repository tree when the API is unavailable. Manually chosen origins stay pinned. Origins and update baselines are stored in `~/.local/state/squirrel/origins.json`.

Squirrel automatically uses proxy settings from `HTTPS_PROXY` or `ALL_PROXY`. On Windows, it can also use the current user's enabled static proxy when no environment proxy is configured. `NO_PROXY` and the bypass rules for a selected Windows proxy apply. Squirrel remembers a recent successful route by host, so `api.github.com` and `github.com` can take different routes. Within the lookup time limit, it can try another available route once after a connection failure, TLS failure, or slow transfer.

Windows uses the system curl. If Schannel specifically reports that certificate revocation information is unavailable, curl retries with best-effort revocation checking. For the same Git transport error, Squirrel can retry Git for Windows with OpenSSL and a temporary bundle of the user’s Windows trusted roots. Certificate and hostname checks stay enabled. GitHub API requests accept compressed responses and limit the decoded response size.

The [hosted index](https://jierqiu1204-star.github.io/squirrel-index/) uses the July 2026 [GitSkills snapshot](https://huggingface.co/datasets/mvaccargiu/gitskills) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The CLI fetches shards automatically, shares them across lookups in the same process, and uses its configured proxy route for the index host. Index requests contain the hash prefix and carry no GitHub token. Maintainers can build full snapshots with `tools/build-gitskills-index.py` and set `SQUIRREL_GITSKILLS_INDEX_URL` at build time to test a different host.

</details>

[Release notes](https://github.com/jierqiu1204-star/Squirrel/releases) · [Product specification (Simplified Chinese)](openspec/specs/skill-manager/spec.md) · [Terminal design inspired by Mole](https://github.com/tw93/Mole)
