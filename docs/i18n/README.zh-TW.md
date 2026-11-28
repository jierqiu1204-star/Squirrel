<p align="center"><img src="../assets/squirrel.png" width="140" alt="抱著橡實的紅松鼠"></p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>用一個輕量的命令列工具管理 AI 程式設計助手的技能，追蹤來源並更新。</strong><br>
Codex · Claude Code · OpenCode</p>
<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="../../README.zh-CN.md">简体中文</a> ·
  <strong>繁體中文</strong> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.pl.md">Polski</a> ·
  <a href="README.pt-BR.md">Português (Brasil)</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.ru.md">Русский</a>
</p>

## 功能

- **依助手檢視** · 先查看共用目錄 `~/.agents/skills/`，再查看本機的 Codex、Claude Code、OpenCode 等助手各自安裝了哪些技能。
- **辨識整組技能** · 只要認出技能集中的一個技能，Squirrel 就會比對同一個儲存庫內的其他技能，將符合的本機安裝項目連到各自的子目錄。
- **依技能更新** · 只檢查技能本身的檔案異動。可以逐項勾選，也可以一次更新所有助手中可更新的技能。

## 快速開始

Homebrew 和 curl 適用於 ARM64 與 x64 的 macOS 和 Linux。Windows 10/11 使用者可[透過 PowerShell 安裝 Squirrel](../../README.zh-CN.md#windows-powershell)。這是私人儲存庫，請先以有讀取權限的帳號執行 `gh auth login --hostname github.com` 登入。

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
```

如果 Git 在加入私人 tap 時要求驗證，執行一次 `gh auth setup-git --hostname github.com` 即可。

### curl

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

在 Bash 或 Zsh 中執行。安裝程式會先驗證封存檔的 SHA-256，再將 `squ` 安裝到 `~/.local/bin`。安裝後可直接執行 `~/.local/bin/squ`。

### 請 AI Agent 安裝

> 請用我已登入的 GitHub 帳號讀取 `jierqiu1204-star/Squirrel` 儲存庫裡的 [llms.txt](../../llms.txt)，在這台電腦上安裝 Squirrel CLI，並執行 `squ --version` 確認版本。

## 使用方式

執行 `squ` 開啟選單。用方向鍵或 `1`–`5` 選擇操作，按 `Enter` 進入。按 `Esc` 回到上一層，在主畫面按 `Q` 離開。

| 選單 | 操作 |
| --- | --- |
| 1. `List` | 按 `/` 搜尋，按 `Enter` 查看技能的本機路徑和來源。依序按 `C`、`O` 可變更來源。 |
| 2. `Install` | 將本機技能移至共用目錄，或從 GitHub、Gitee 網址安裝。若已安裝 Claude Code，從網址安裝時也可選擇它的目錄。 |
| 3. `Update` | 按空白鍵勾選，再按 `Enter` 更新所選項目。即使清單已篩選，按 `A` 仍會更新所有目錄中可更新的技能。 |
| 4. `Consolidate` | 將選取的技能移至 `~/.agents/skills/`。Claude Code 的技能會複製一份，原件仍可供 Claude 使用。 |
| 5. `Remove` | 按空白鍵勾選要移除的項目，按 `Enter` 檢查路徑與受影響的連結，再按一次 `Enter` 確認移除。 |

在三個支援多選的畫面中，`/` 可依名稱篩選，`Tab` 可在全部技能與目錄清單之間切換。

## 追蹤來源

Squirrel 會先讀取安裝記錄和本機 Git 資訊。若來源仍不明，就用安裝目錄名稱和 `SKILL.md` 中宣告的名稱搜尋 GitHub。清單內容會留在本機，用來比對儲存庫目前和過去的版本。如果多個儲存庫都符合，優先選擇星號數最多的儲存庫。

`System skill` 代表已辨識的系統技能。在詳細資料中按 `L` 可將自製技能標記為 `Local skill`，再按一次即可取消。`No tracked origin` 表示仍在尋找或尚未確認來源，可在詳細資料中按 `R` 重試。

<details>
<summary>搜尋限制與本機記錄</summary>

匿名搜尋時最多同時搜尋兩個安裝項目，設定 GitHub 權杖後最多三個。每項有 30 秒，可比對最多 3 條本機線索和 5 個不同的索引候選項目。經過 15 秒且索引已傳回候選項目時，剩餘時間用於驗證。技能集的歷史版本另有 30 秒。搜尋未命中或中斷的結果會保留至下次啟動。

只有 `SKILL.md` 內容相同且能對應到唯一的可安裝路徑，才算驗證成功。優先選擇星號數已知的儲存庫，同分時依儲存庫全名的字母順序決定。之後驗證的技能集可能取代自動比對的來源。指定 Gitee 來源時可使用 `GITEE_TOKEN`。將 `SQUIRREL_HOME` 設為已存在的目錄，即可用獨立的技能清單試用。

設定 `GH_TOKEN` 或 `GITHUB_TOKEN` 可啟用 GitHub 程式碼搜尋。若 API 傳回 HTTP 403，仍可透過 Git 驗證候選項目。自動搜尋會保留手動指定的來源。來源和更新基準儲存在 `~/.local/state/squirrel/origins.json`。

</details>

[版本紀錄](https://github.com/jierqiu1204-star/Squirrel/releases) · [完整產品規格（簡體中文）](../../openspec/specs/skill-manager/spec.md) · [終端機選單設計靈感來自 Mole](https://github.com/tw93/Mole)
