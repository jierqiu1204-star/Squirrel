<p align="center">
  <img src="docs/assets/squirrel.png" width="140" alt="一只抱着橡果的红松鼠">
</p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>用一个超轻量的命令行工具管理 AI 技能（skills）、追踪来源并获取更新。</strong><br>
支持 Codex、Claude Code、OpenCode 等本地编程助手。</p>
<p align="center"><a href="README.md">English</a> · <strong>简体中文</strong></p>
<p align="center">
  <a href="#快速开始">快速开始</a> ·
  <a href="#使用指南">使用指南</a> ·
  <a href="#来源追踪">来源追踪</a> ·
  <a href="https://github.com/jierqiu1204-star/Squirrel/releases/latest">下载最新版</a>
</p>

本机已经有一批带 `SKILL.md` 的技能？运行 `squ`，就能看到每个技能装在哪个目录、来自哪个仓库，以及有没有更新。Squirrel 按需启动，整个程序只有一个原生可执行文件。v0.1.0 的 Mac 版（Apple 芯片）仅 2.3 MiB。

## 快速开始

macOS 和 Linux 用户可以用 Homebrew 或 curl 直接安装适用于 ARM64 或 x64 的 `squ`。Windows 用户可从[下载表](#手动下载)获取原生安装包。

仓库目前为私有。以下示例使用有仓库读取权限的 GitHub CLI 账号，可通过 `gh auth login --hostname github.com` 登录。也可以按下方的说明直接用令牌安装。

### Homebrew

Git 需要能通过 HTTPS 克隆这个私有仓库。使用 GitHub CLI 的用户运行一次 `gh auth setup-git --hostname github.com` 即可配置。

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
squ --version
```

升级 CLI 时，先运行 `brew update`，再把上面安装命令中的 `install` 换成 `upgrade` 执行。

### curl

在 Bash 或 Zsh 中运行下面的命令，即可通过 GitHub 临时下载链接安装到 `~/.local/bin`。安装脚本会先核对发布包的 SHA-256，再替换可执行文件。

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

运行 `~/.local/bin/squ --version` 可检查安装结果。如果终端找不到 `squ`，可将 `export PATH="$HOME/.local/bin:$PATH"` 加入 shell 配置。再次运行安装命令即可升级，也可通过 `SQUIRREL_INSTALL_DIR` 指定安装目录。

<details>
<summary>不用 GitHub CLI，直接用令牌安装</summary>

将有本仓库 **Contents: read** 权限的令牌导出为 `GH_TOKEN`。使用 Homebrew 时，先为 Git 配置 HTTPS 凭据，以便添加 tap，然后在安装或升级命令前加上 `HOMEBREW_GITHUB_API_TOKEN="$GH_TOKEN"`。使用 curl 时，运行以下命令。

```sh
set -o pipefail
printf 'Authorization: Bearer %s\n' "$GH_TOKEN" |
  curl -qfsS -H @- -H 'Accept: application/vnd.github.raw+json' \
    https://api.github.com/repos/jierqiu1204-star/Squirrel/contents/install.sh | sh
```

</details>

### 手动下载

| 平台 | 下载 | 运行方式 |
| --- | --- | --- |
| macOS · Apple 芯片 | [squ-macos-arm64.tar.gz](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-macos-arm64.tar.gz) | 解压后运行 `./squ`。 |
| macOS · Intel 芯片 | [squ-macos-x64.tar.gz](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-macos-x64.tar.gz) | 解压后运行 `./squ`。 |
| Linux · x64 | [squ-linux-x64.tar.gz](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-linux-x64.tar.gz) | 解压后运行 `./squ`。 |
| Linux · ARM64 | [squ-linux-arm64.tar.gz](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-linux-arm64.tar.gz) | 解压后运行 `./squ`。 |
| Windows 10/11 · x64 | [squ-windows-x64.zip](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-windows-x64.zip) | 解压后运行 `.\install.cmd`。 |
| Windows 10/11 · ARM64 | [squ-windows-arm64.zip](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/squ-windows-arm64.zip) | 解压后运行 `.\install.cmd`。 |

Release 中的 [SHA256SUMS-unix](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/SHA256SUMS-unix) 可用于校验四个 tar.gz 包，[SHA256SUMS](https://github.com/jierqiu1204-star/Squirrel/releases/latest/download/SHA256SUMS) 可用于校验 Windows ZIP 包。

在 Windows 上，将 `install.cmd` 和 `squ.exe` 放在同一目录。运行安装脚本后，`%LOCALAPPDATA%\Programs\Squirrel` 会加入当前用户的 `PATH`。新开一个 PowerShell 或命令提示符（cmd）窗口，输入 `squ` 即可启动。也可以直接在解压目录运行 `.\squ.exe`。

### 从源码安装

在 macOS、Linux 或 Windows 上装好 Rust 1.89 或更高版本后，运行以下命令。

```sh
git clone https://github.com/jierqiu1204-star/Squirrel.git
cd Squirrel
cargo install --locked --path .
squ
```

Squirrel 通过 `curl` 发起网络请求，并通过 `git` 核对仓库历史或在 API 受限时继续验证。Windows 版使用原生 `curl.exe` 和 Git for Windows。安装包含符号链接的技能时，可能需要开启 Windows 开发者模式或取得创建符号链接的权限。

## 使用指南

```text
➤ 1. List          Find installed skills by agent
  2. Install       Import a local skill or install from a URL
  3. Update        Update selected skills or update all
  4. Consolidate   Move or copy skills to ~/.agents/skills/
  5. Remove        Remove selected skill installations
```

用方向键或数字 `1`–`5` 选择操作，按 `Enter` 打开。按 `Esc` 返回上一级，在主菜单按 `Q` 退出。

| 菜单项 | 用法 |
| --- | --- |
| List · 查看 | 进入共享目录或某个编程助手的目录。按 `/` 搜索，按 `Enter` 查看路径和来源，依次按 `C`、`O` 可更改来源。 |
| Install · 安装 | 将本地技能移入 `~/.agents/skills/`，或从 GitHub、Gitee 链接安装。若本机已有 Claude Code 目录，从链接安装时也可以选择该目录。 |
| Update · 更新 | 用空格键勾选技能，按 `Enter` 更新所选项。按 `A` 可更新所有目录中有更新的技能，即使当前列表已筛选。Squirrel 按技能所在目录判断更新。 |
| Consolidate · 整理 | 将选中的技能移到共享目录。对于 Claude Code，Squirrel 会复制一份到共享目录，原安装仍可使用。 |
| Remove · 移除 | 勾选要移除的安装项，按 `Enter` 核对路径和受影响的链接，再按一次 `Enter` 确认移除。 |

在三个支持多选的页面中，按 `/` 可按名称筛选，按 `Tab` 可在全部技能和目录列表之间切换。切换后会保留已勾选的项目。在 Windows 上，`~` 表示当前用户的主目录。

## 来源追踪

来源（origin）是技能对应的远程仓库或仓库子目录。对于安装 Squirrel 前就已存在的技能，Squirrel 会先读取安装记录和本地 Git 跟踪信息。若仍缺少来源，再用 `SKILL.md` 中声明的名称和本地安装目录名搜索 GitHub。清单内容只在本机比对。

只有当仓库当前版本或历史版本中的 `SKILL.md` 与本地内容一致，且能唯一定位到一个可安装路径时，Squirrel 才会认定匹配。如果多个仓库都通过验证，优先选择 GitHub 星标最多的仓库。匹配到技能合集后，Squirrel 会用同一仓库中的其他技能直接比对本地安装，并将每个匹配项绑定到各自的子目录。

| List 中的显示 | 含义 |
| --- | --- |
| 远程链接 | 已追踪该技能的来源。打开详情可查看路径，按 `R` 可重新核对 GitHub 来源。 |
| `System skill` | 已识别为 Codex 自带技能、与其匹配的副本，或已注册的 Skillbox 辅助技能。 |
| `Local skill` | 你已在详情中按 `L` 将其标记为自己编写的技能。再按一次 `L` 可恢复自动查找。 |
| `No tracked origin` | 仍在查找，或尚未找到能验证的匹配项。打开详情可查看进度、重试或手动指定来源。 |

<details>
<summary>搜索限制、访问令牌和本地数据</summary>

Squirrel 最多同时为两个安装项查找来源，每项从开始执行起有 30 秒。每项最多核对 3 条本地线索，安装目录名和清单声明名合计最多核对 5 个不同的索引候选。查找满 15 秒且索引已返回候选时，剩余时间用于验证。合集的历史版本匹配另有 30 秒预算。重新启动后，Squirrel 仍会记得哪些搜索没有匹配或曾被中断。

仓库名称、描述、README 和提交信息都可用于查找候选。设置 `GH_TOKEN` 或 `GITHUB_TOKEN` 可启用 GitHub 代码搜索。若 API 返回 HTTP 403，Squirrel 可通过 Git 验证已知候选。对于手动指定的 Gitee 来源，可使用 `GITEE_TOKEN`。

星标数已知的仓库优先。星标数相同时，按仓库全名的字母顺序选择。之后若验证到更合适的合集，Squirrel 可调整自动匹配的来源。自动查找会保留你手动指定的来源。

Squirrel 将来源记录和判断更新所用的基准保存在 `~/.local/state/squirrel/origins.json`。将 `SQUIRREL_HOME` 设为一个已存在的目录，就可以用一套独立的本地技能目录试用。

</details>

终端菜单的布局灵感来自 [Mole](https://github.com/tw93/Mole)。各项操作的完整规则见[产品规格](openspec/specs/skill-manager/spec.md)。
