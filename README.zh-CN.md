<p align="center"><img src="docs/assets/squirrel.png" width="140" alt="一只抱着橡果的红松鼠"></p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>用一个超轻量的 CLI 管理 AI 编程助手的技能，追踪来源，按需更新。</strong><br>
Codex · Claude Code · OpenCode</p>
<p align="center">
  <a href="README.md">English</a> ·
  <strong>简体中文</strong> ·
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

## 功能

- **按 agent 查看**：搜索本机 `~/.agents/skills` 以及 Codex、Claude Code、Pi 等各个 agent 的 skill 目录。
- **识别整套技能** · 找到合集里的一个技能后，Squirrel 会用同一仓库里的其他技能比对本地安装，将每个匹配项直接关联到对应的子目录。
- **按技能更新** · 只检查技能自身文件的变化。可以逐项选择，也可以一次更新所有助手中有更新的技能。

![Squirrel 主菜单显示 List、Install、Update、Consolidate 和 Remove](docs/assets/squ-home.png)

## 快速开始

Squirrel 支持 macOS、Linux 和 Windows 10/11，提供 x64 和 ARM64 安装包。

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
brew install jierqiu1204-star/squirrel/squ
```

### curl

在 Bash 或 Zsh 中运行。脚本会核对安装包的 SHA-256，并把 `squ` 安装到 `~/.local/bin`。

```sh
set -o pipefail
curl -fsSL https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.sh | sh
```

### Windows PowerShell

脚本会按本机架构选择安装包，校验 SHA-256，并为当前用户安装 `squ`。

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing 'https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.ps1')))
```

安装后，重新打开 PowerShell 或 cmd，运行 `squ`。

### 让 AI Agent 安装

> 请阅读 <https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/llms.txt>，为这台电脑安装 Squirrel CLI，完成后运行 `squ --version` 验证。

## 使用指南

运行 `squ` 打开菜单。用方向键或 `1`–`5` 选择操作，按 `Enter` 进入。按 `Esc` 返回上一级，在首页按 `Q` 退出。下方截图和快捷键以当前 `main` 分支为准。

| 菜单 | 操作 |
| --- | --- |
| 1. `List` | 按 agent 浏览，按 `/` 按名称搜索，选中 skill 后按 `Enter` 查看路径和来源。依次按 `C`、`O` 可输入新链接，也可输入 `local` 停止追踪。 |
| 2. `Install` | 将本地 skill 移入 `~/.agents/skills/`，或通过 GitHub、Gitee 链接安装。检测到 Claude Code 时，从链接安装也可选择它的目录。 |
| 3. `Update` | 按空格勾选，按 `Enter` 更新所选项。按 `A` 更新所有目录中有新版的 skill，即使当前列表已筛选。 |
| 4. `Consolidate` | 将选中的 skill 移到 `~/.agents/skills/`。Claude Code 的 skill 会复制一份，原件仍可供 Claude 使用。 |
| 5. `Remove` | 按空格勾选，按 `Enter` 核对将移除的路径和受影响的链接，再按一次 `Enter` 确认。 |

在 `Update`、`Consolidate` 和 `Remove` 中，按 `/` 按名称筛选，按 `Tab` 在技能清单和目录列表间切换，按 `Q` 取消。

![List 按目录列出共享技能，以及 Codex、Claude Code、OpenCode 和 Pi 的技能数量](docs/assets/squ-list.png)

<details>
<summary>整理到共享目录</summary>

![Consolidate 显示每个技能将复制还是移动到共享目录](docs/assets/squ-consolidate.png)

</details>

## 来源追踪

1. **读取安装记录。** Squirrel 优先检查安装锁文件、本机 Git 信息和 `gh skill install` 记录的来源。必要时到 GitHub 核验记录的路径、清单或安装时的目录树。
2. **查找候选。** Squirrel 用 `SKILL.md` 的 Git blob 哈希查询托管的 [GitSkills 索引](https://jierqiu1204-star.github.io/squirrel-index/)。清单使用 CRLF 换行时，也核对转换为 LF 后的哈希。索引无法确认来源时，再按安装目录名和清单声明名搜索 GitHub。
3. **核验来源。** Squirrel 核对候选仓库的当前目录树，必要时检查 Git 历史。按清单内容匹配时，必须能定位到唯一的可安装路径。GitHub 星标数用于候选排序，已确认的合集可继续匹配本地其他 skill。

`List` 会显示来源、搜索阶段或已记录的错误。首页或列表出现 `F Issues` 时，按 `F` 查看待确认项，按 `Enter` 看详情。按 `R` 可批量重试，也可在详情里重试单项。`System skill` 表示已识别的系统技能。在详情按 `L` 可将来源待确认的 skill 标为 `Local skill`，再按一次可取消。

<details>
<summary>搜索选项与本地记录</summary>

公开的 GitHub 查询可匿名进行。Squirrel 支持 `GH_TOKEN` 和 `GITHUB_TOKEN`，需要认证时也可调用已登录的 `gh`。默认最多并行搜索两个 skill，可用 GitHub 代码搜索时最多三个。每项出队后最多查找 60 秒，合集的后台历史核验另有 30 秒。

托管索引使用 [GitSkills 2026 年 7 月快照](https://huggingface.co/datasets/mvaccargiu/gitskills)，数据采用 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)。索引请求只带哈希前缀，清单内容、完整哈希和 GitHub 凭据留在本机。

Squirrel 使用 `HTTPS_PROXY`、`ALL_PROXY` 或 Windows 已启用的静态代理，并遵循 `NO_PROXY`。来源和更新基准保存在 `~/.local/state/squirrel/origins.json`。可将 `SQUIRREL_HOME` 设为一个已有目录来试用独立清单。

</details>
