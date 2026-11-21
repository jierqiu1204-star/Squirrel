<p align="center">
  <img src="docs/assets/squirrel.png" width="140" alt="A red squirrel holding an acorn">
</p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>An ultra-lightweight CLI to manage, track, and update AI agent skills.</strong><br>
For Codex, Claude Code, OpenCode, and other local coding agents.</p>
<p align="center"><strong>English</strong> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#using-squ">Using squ</a> ·
  <a href="#origin-tracking">Origin tracking</a> ·
  <a href="https://github.com/jierqiu1204-star/Squirrel/releases/latest">Latest release</a>
</p>

Already have a directory full of `SKILL.md` files? Run `squ` to see which agent has each skill, find its upstream repository, and check whether that skill has changed. Squirrel runs on demand as a single native executable. The v0.1.0 binary for Apple silicon is 2.3 MiB.

## Quick start

On macOS and Linux, Homebrew and curl both install a prebuilt `squ` for ARM64 or x64. On Windows, use the native installer in the [download table](#manual-download).

This repository is private. The examples use a GitHub CLI login with read access to Squirrel. Sign in with `gh auth login --hostname github.com`, or use the token-only instructions below.

### Homebrew

Git must be able to clone this private repository over HTTPS. If you use GitHub CLI, `gh auth setup-git --hostname github.com` configures that access once.

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
squ --version
```

To upgrade the CLI, run `brew update`, then repeat the install command with `upgrade` in place of `install`.

### curl

In Bash or Zsh, get a temporary download link from GitHub and install `squ` in `~/.local/bin`. The installer verifies the release archive with SHA-256 before replacing the executable.

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

Run `~/.local/bin/squ --version` to check the installation. If needed, add `export PATH="$HOME/.local/bin:$PATH"` to your shell profile. Run the installer again to upgrade, or set `SQUIRREL_INSTALL_DIR` to choose another directory.

<details>
<summary>Install with a token and no GitHub CLI</summary>

Export a token with **Contents: read** access to this repository as `GH_TOKEN` in your shell. For Homebrew, configure Git's HTTPS credentials for the tap and use `HOMEBREW_GITHUB_API_TOKEN="$GH_TOKEN"` with the install or upgrade command. For curl, run the following.

```sh
set -o pipefail
printf 'Authorization: Bearer %s\n' "$GH_TOKEN" |
  curl -qfsS -H @- -H 'Accept: application/vnd.github.raw+json' \
    https://api.github.com/repos/jierqiu1204-star/Squirrel/contents/install.sh | sh
```

</details>

### Manual download

| Platform | Download | Run |
| --- | --- | --- |
| macOS · Apple silicon | [squ-macos-arm64.tar.gz](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-macos-arm64.tar.gz) | Extract the archive and run `./squ`. |
| macOS · Intel | [squ-macos-x64.tar.gz](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-macos-x64.tar.gz) | Extract the archive and run `./squ`. |
| Linux · x64 | [squ-linux-x64.tar.gz](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-linux-x64.tar.gz) | Extract the archive and run `./squ`. |
| Linux · ARM64 | [squ-linux-arm64.tar.gz](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-linux-arm64.tar.gz) | Extract the archive and run `./squ`. |
| Windows 10/11 · x64 | [squ-windows-x64.zip](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-windows-x64.zip) | Extract the ZIP and run `.\install.cmd`. |
| Windows 10/11 · ARM64 | [squ-windows-arm64.zip](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-windows-arm64.zip) | Extract the ZIP and run `.\install.cmd`. |

The release includes [SHA256SUMS-unix](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/SHA256SUMS-unix) for all four tarballs and [SHA256SUMS](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/SHA256SUMS) for the Windows ZIP files.

On Windows, keep `install.cmd` next to `squ.exe`. The installer adds `%LOCALAPPDATA%\Programs\Squirrel` to your user PATH. Open a new PowerShell or Command Prompt and run `squ`. You can also launch `.\squ.exe` directly from the extracted folder.

### Build from source

With Rust 1.89 or later installed, run the following on macOS, Linux, or Windows.

```sh
git clone https://github.com/jierqiu1204-star/Squirrel.git
cd Squirrel
cargo install --locked --path .
squ
```

Squirrel uses `curl` for remote requests and `git` to check repository history or handle API limits. On Windows it uses native `curl.exe` and Git for Windows. Installing a skill that contains symbolic links may require Windows Developer Mode or permission to create links.

## Using squ

```text
➤ 1. List          Find installed skills by agent
  2. Install       Import a local skill or install from a URL
  3. Update        Update selected skills or update all
  4. Consolidate   Move or copy skills to ~/.agents/skills/
  5. Remove        Remove selected skill installations
```

Choose an action with the arrow keys or `1`–`5`, then press `Enter`. Use `Esc` to go back and `Q` to quit from the home screen.

| Action | What you can do |
| --- | --- |
| List | Open the shared directory or an agent’s own directory. Press `/` to search, `Enter` for the path and origin, or `C` then `O` to change the origin. |
| Install | Move a local skill into `~/.agents/skills/`, or install a skill from a GitHub or Gitee URL. If a Claude Code directory exists, you can choose it as the remote install destination. |
| Update | Mark individual updates with `Space` and apply them with `Enter`. Press `A` to update all available skills across all directories, even from a filtered view. Changes elsewhere in the same repository do not count as updates to the skill. |
| Consolidate | Move selected agent skills into the shared directory. Squirrel copies selected Claude Code skills so their Claude installations remain usable. |
| Remove | Mark the installations, press `Enter` to review their paths and affected links, then press `Enter` again to remove them. |

In the three multi-select views, `/` filters by name and `Tab` switches between all skills and directories. Your selections carry across both views. On Windows, `~` denotes your user profile.

## Origin tracking

You can point Squirrel at skills installed before you had `squ`. It reads installation records and local Git tracking information first. For skills that still need an origin, it searches GitHub using the manifest name and the installation directory name. The contents of your local manifest stay on your machine.

A match requires the same `SKILL.md` contents at a unique installable path in the repository’s current tree or history. Among verified matches, Squirrel prefers the repository with the most GitHub stars. When it recognizes a collection, it checks its other skills against your installations and binds each match to its exact subdirectory.

| What List shows | What it means |
| --- | --- |
| A remote URL | The skill has a tracked source. Open its details to inspect the path, or press `R` to recheck a GitHub origin. |
| `System skill` | Squirrel recognizes a bundled Codex skill, a matching copy, or a registered Skillbox helper. |
| `Local skill` | You marked the skill as your own with `L` in its details. Press `L` again to resume discovery. |
| `No tracked origin` | Discovery is pending or has not verified a match. Open the details to see the status, retry, or set the origin manually. |

<details>
<summary>Search limits, credentials, and local state</summary>

Squirrel searches up to two installations at once. Each gets 30 seconds from the time its worker starts. It checks up to three local hints and five distinct index candidates shared between the install name and declared name. After 15 seconds, a nonempty index result lets it reserve the remaining time for verification. Collection history has its own 30-second budget. Misses and interrupted searches are remembered across restarts.

Repository names, descriptions, READMEs, and commit messages can supply candidates. Set `GH_TOKEN` or `GITHUB_TOKEN` to include GitHub code search. Git can verify a known candidate when the API returns HTTP 403. Explicit Gitee origins support `GITEE_TOKEN`.

Known star counts take precedence over unknown counts. Ties use the repository’s full name in alphabetical order. A later verified collection can improve an automatically chosen origin. Manually chosen origins stay pinned during automatic discovery.

Squirrel saves origins and update baselines in `~/.local/state/squirrel/origins.json`. Set `SQUIRREL_HOME` to an existing directory to try the CLI with an isolated inventory.

</details>

The terminal menu takes inspiration from [Mole](https://github.com/tw93/Mole). For the complete behavior of each command, see the [product specification](openspec/specs/skill-manager/spec.md).
