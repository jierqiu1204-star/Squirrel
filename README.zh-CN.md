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

- **按助手查看** · 先看共享目录 `~/.agents/skills/`，再看本机 Codex、Claude Code、OpenCode 等助手各自安装了哪些技能。
- **识别整套技能** · 找到合集里的一个技能后，Squirrel 会用同一仓库里的其他技能比对本地安装，将每个匹配项直接关联到对应的子目录。
- **按技能更新** · 只检查技能自身文件的变化。可以逐项选择，也可以一次更新所有助手中有更新的技能。

## 快速开始

Homebrew 和 curl 支持 macOS 和 Linux 的 ARM64、x64 版本。Windows 10/11 可用 PowerShell 安装原生版。仓库目前为私有，请先运行 `gh auth login --hostname github.com`，登录有读取权限的 GitHub 账号。

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
```

如果 Git 在添加私有 tap 时提示需要凭据，运行一次 `gh auth setup-git --hostname github.com` 即可。

### curl

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

在 Bash 或 Zsh 中运行。脚本会核对安装包的 SHA-256，再把 `squ` 装到 `~/.local/bin`。安装后可以直接运行 `~/.local/bin/squ`。

### Windows PowerShell

安装 GitHub CLI 并按上面的步骤登录。在 PowerShell 中运行下方命令。脚本会选择 x64 或 ARM64 安装包，校验 SHA-256，并为当前用户安装 `squ`。 [GitHub CLI](https://cli.github.com/)

```powershell
& { $script = gh api --hostname github.com -H 'Accept: application/vnd.github.raw+json' repos/jierqiu1204-star/Squirrel/contents/install.ps1; if ($LASTEXITCODE -ne 0 -or -not $script) { throw 'Could not download the Squirrel installer.' }; & ([scriptblock]::Create(($script -join [Environment]::NewLine))) }
```

安装后，重新打开 PowerShell 或 cmd，运行 `squ`。

### 让 AI Agent 安装

> 请用我已登录的 GitHub 账号读取 `jierqiu1204-star/Squirrel` 仓库中的 [llms.txt](llms.txt)，为这台电脑安装 Squirrel CLI，完成后运行 `squ --version` 验证。

## 使用指南

运行 `squ` 打开菜单。用方向键或 `1`–`5` 选择操作，按 `Enter` 进入。`Esc` 返回上一级，在首页按 `Q` 退出。

| 菜单 | 操作 |
| --- | --- |
| 1. `List` | 按 `/` 搜索，按 `Enter` 查看技能的本地路径和来源。依次按 `C`、`O` 可更改来源。 |
| 2. `Install` | 将本地技能移入共享目录，或从 GitHub、Gitee 链接安装。本机已有 Claude Code 时，从链接安装也可以选它的目录。 |
| 3. `Update` | 按空格勾选，按 `Enter` 更新所选项。按 `A` 会更新所有目录中有更新的技能，即使当前列表已筛选。 |
| 4. `Consolidate` | 将所选技能移到 `~/.agents/skills/`。Claude Code 的技能会复制一份，原件仍可供 Claude 使用。 |
| 5. `Remove` | 按空格勾选，按 `Enter` 核对将移除的路径和受影响的链接，再按一次 `Enter` 确认移除。 |

在三个多选页面中，`/` 可按名称筛选，`Tab` 可在全部技能和目录列表之间切换。

## 来源追踪

Squirrel 先读安装器的锁文件、本地 Git 信息，以及 `gh skill install` 写入 `SKILL.md` 的来源。对于独立副本，它会到 GitHub 核对记录的路径与清单内容，或核对安装时的目录树 SHA。仍需查找候选时，Squirrel 按文件原始字节的 Git blob 哈希查询托管的 GitSkills 分片；如果文件含有 CRLF，再查一份仅将 CRLF 转为 LF 的指纹。清单内容留在本机。Squirrel 优先核验高星仓库，也可以按安装目录名和清单声明的名称搜索。

`System skill` 表示已识别的系统技能。在详情中按 `L` 可将自己编写的技能标记为 `Local skill`，再按一次可取消。技能列表会直接显示排队状态、当前查找阶段，以及未能确认来源的原因。首页和列表按原因汇总未确认项，按 `F` 可一起查看受影响的安装项，选中一行即可看到保存的错误。按 `R` 批量重试，或在技能详情中单独重试。

<details>
<summary>搜索限制与本地记录</summary>

默认最多同时查找两个安装项，可使用 GitHub 代码搜索时最多三个。每项从出队开始计时，最多 60 秒，其中包括等待网络响应的时间。后台合集历史核验另有 30 秒。查完未匹配和中途失败的结果都会保留到下次启动。达到时限时，还会保留当时正在进行的阶段及已收到的具体错误。

按内容核验时，仓库当前或历史版本中的清单必须与其中一种指纹一致，并能定位到安装记录指定的路径或唯一的可安装路径。`gh` 安装项还可以通过安装时的目录树 SHA 核验。已核验的安装记录优先。按内容匹配时，已知星标数的仓库优先，同分按仓库全名排序。后来核验的合集可以改进自动匹配结果。指定 Gitee 来源时可使用 `GITEE_TOKEN`。将 `SQUIRREL_HOME` 设为一个已有目录，即可用独立的技能清单试用。

GitHub 的公开查询可匿名进行，也支持已有的 `GH_TOKEN` 或 `GITHUB_TOKEN`。遇到匿名额度耗尽、代码搜索等需要身份的情况时，Squirrel 可直接调用已登录的 `gh api`。API 不可用时还可以通过 Git 读取仓库目录树。手动指定的来源会保留。来源和更新基准保存在 `~/.local/state/squirrel/origins.json`。

Squirrel 会自动使用 `HTTPS_PROXY` 或 `ALL_PROXY` 中已有的代理。在 Windows 上，未配置环境代理时，还可以使用当前用户已启用的静态代理。`NO_PROXY` 和所选 Windows 代理的绕过规则仍然有效。Squirrel 按域名记住最近成功的路线，`api.github.com` 和 `github.com` 可以走不同路线。连接或 TLS 失败、传输持续过慢时，可在查找时限内换用另一条可用路线重试一次。

Windows 使用系统自带的 curl。Schannel 明确报告无法获取证书吊销信息时，curl 会在重试时尽力检查吊销状态。Git 遇到同一错误时，Squirrel 可以用 Git for Windows 的 OpenSSL 后端和从当前用户的 Windows 受信任根证书生成的临时证书包重试。证书链和主机名校验保持开启。

[托管索引](https://jierqiu1204-star.github.io/squirrel-index/)基于采用 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 的 [GitSkills 2026 年 7 月快照](https://huggingface.co/datasets/mvaccargiu/gitskills)。客户端自动拉取所需分片，在当前进程中复用，且索引服务可使用现有代理策略。分片请求只带哈希前缀，不发送 GitHub token。维护者可以用 `tools/build-gitskills-index.py` 构建全量快照，并在构建 `squ` 时设定 `SQUIRREL_GITSKILLS_INDEX_URL` 以测试其他地址。

GitHub API 请求支持压缩响应，并限制解压后的响应大小。代码搜索给出的文件路径可用于优先核对，树接口请求失败时可用 Git 浅层获取当前仓库树。自动匹配仍要求清单内容一致，并定位到唯一的可安装路径。

</details>

[发布记录](https://github.com/jierqiu1204-star/Squirrel/releases) · [完整产品规格](openspec/specs/skill-manager/spec.md) · [终端菜单灵感来自 Mole](https://github.com/tw93/Mole)
