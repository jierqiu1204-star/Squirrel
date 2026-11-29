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

- **依 agent 檢視**：搜尋本機 `~/.agents/skills`，以及 Codex、Claude Code、Pi 等 agent 的 skill 目錄。
- **辨識整組技能** · 只要認出技能集中的一個技能，Squirrel 就會比對同一個儲存庫內的其他技能，將符合的本機安裝項目連到各自的子目錄。
- **依技能更新** · 只檢查技能本身的檔案異動。可以逐項勾選，也可以一次更新所有助手中可更新的技能。

![Squirrel 主選單](../assets/squ-home.png)

## 快速開始

Squirrel 支援 macOS、Linux 和 Windows 10/11，提供 x64 和 ARM64 安裝套件。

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

在 Bash 或 Zsh 中執行。安裝程式會先驗證封存檔的 SHA-256，再將 `squ` 安裝到 `~/.local/bin`。安裝後可直接執行 `~/.local/bin/squ`。

### Windows PowerShell

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing 'https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.ps1')))
```

安裝後，重新開啟 PowerShell 或命令提示字元，再執行 `squ`。

### 請 AI Agent 安裝

> 請閱讀 <https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/llms.txt>，在這台電腦上安裝 Squirrel CLI，並執行 `squ --version` 驗證。

## 使用方式

執行 `squ` 開啟選單。用方向鍵或 `1`–`5` 選擇操作，按 `Enter` 進入。按 `Esc` 回到上一層，在主畫面按 `Q` 離開。 下方畫面和快捷鍵以目前的 `main` 分支為準。

| 選單 | 操作 |
| --- | --- |
| 1. `List` | 依 agent 瀏覽，按 `/` 依名稱搜尋，按 `Enter` 查看路徑與來源。依次按 `C`、`O` 可輸入新連結，也可輸入 `local` 停止追蹤。 |
| 2. `Install` | 將本機技能移至共用目錄，或從 GitHub、Gitee 網址安裝。若已安裝 Claude Code，從網址安裝時也可選擇它的目錄。 |
| 3. `Update` | 按空白鍵勾選，再按 `Enter` 更新所選項目。即使清單已篩選，按 `A` 仍會更新所有目錄中可更新的技能。 |
| 4. `Consolidate` | 將選取的技能移至 `~/.agents/skills/`。Claude Code 的技能會複製一份，原件仍可供 Claude 使用。 |
| 5. `Remove` | 按空白鍵勾選要移除的項目，按 `Enter` 檢查路徑與受影響的連結，再按一次 `Enter` 確認移除。 |

在三個支援多選的畫面中，`/` 可依名稱篩選，`Tab` 可在全部技能與目錄清單之間切換。

![各個 agent 的 skill 目錄和數量](../assets/squ-list.png)

## 追蹤來源

Squirrel 先查安裝記錄和本機 Git 資訊。若來源仍待確認，會用 `SKILL.md` 的雜湊查詢 [GitSkills 索引](https://jierqiu1204-star.github.io/squirrel-index/)，必要時再依 skill 名稱搜尋 GitHub。Squirrel 會核對目前的目錄樹或 Git 歷史。依內容配對時，必須對應到唯一可安裝的路徑。

清單會顯示來源、查找階段或錯誤。出現 `F Issues` 時，按 `F` 查看仍待確認的項目，按 `Enter` 查看詳情，或按 `R` 重試。在詳情中，按 `L` 可將來源待確認的 skill 標記為本機 skill，或清除標記。

最多同時搜尋兩個來源，可使用 GitHub 程式碼搜尋時最多三個。每項自開始後最多查找 60 秒，技能集的歷史核對另有 30 秒。需要驗證身分時可用 `GH_TOKEN`、`GITHUB_TOKEN`，或已登入的 `gh`。
