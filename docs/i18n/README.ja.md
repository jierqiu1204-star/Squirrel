<p align="center"><img src="../assets/squirrel.png" width="140" alt="ドングリを抱えた赤リス"></p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>AI コーディングエージェントのスキルを管理し、配布元の特定から更新まで行える軽量 CLI。</strong><br>
Codex · Claude Code · OpenCode</p>
<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="../../README.zh-CN.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <strong>日本語</strong> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.pl.md">Polski</a> ·
  <a href="README.pt-BR.md">Português (Brasil)</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.ru.md">Русский</a>
</p>

## 主な機能

- **エージェント別の一覧** · 共有ディレクトリ `~/.agents/skills/` を先頭に、Codex、Claude Code、OpenCode などが個別に持つスキルを確認できます。
- **スキル集をまとめて照合** · スキル集に含まれる一つを特定すると、同じリポジトリのほかのスキルもローカルのものと照合し、一致したスキルをそれぞれのサブディレクトリに紐づけます。
- **スキル単位で更新** · 各スキルのファイルに変更があるかを確認します。更新対象を選ぶことも、全エージェントのスキルをまとめて更新することもできます。

## クイックスタート

Homebrew と curl は macOS と Linux の ARM64・x64 に対応しています。Windows 10/11 では [PowerShell で Squirrel をインストール](../../README.md#windows-powershell)できます。プライベートリポジトリのため、最初に読み取り権限のあるアカウントで `gh auth login --hostname github.com` を実行してください。

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
```

プライベート tap を追加する際に Git の認証を求められたら、`gh auth setup-git --hostname github.com` を一度実行してください。

### curl

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

Bash または Zsh で実行します。インストーラーはアーカイブの SHA-256 を検証し、`squ` を `~/.local/bin` に配置します。`~/.local/bin/squ` で直接起動できます。

### AI エージェントにインストールを依頼

> ログイン済みの GitHub アカウントを使って `jierqiu1204-star/Squirrel` の [llms.txt](../../llms.txt) を読み、この端末に Squirrel CLI をインストールしてください。最後に `squ --version` で動作を確認してください。

## 使い方

`squ` でメニューを開きます。矢印キーまたは `1`～`5` で項目を選び、`Enter` で開きます。`Esc` で戻り、ホーム画面で `Q` を押すと終了します。

| メニュー | 操作 |
| --- | --- |
| 1. `List` | `/` で検索し、`Enter` でローカルのパスと配布元を確認します。`C`、`O` の順に押すと配布元を変更できます。 |
| 2. `Install` | ローカルのスキルを共有ディレクトリに移動するか、GitHub や Gitee の URL からインストールします。Claude Code があれば、そのディレクトリも URL からのインストール先に選べます。 |
| 3. `Update` | スペースキーで選択し、`Enter` で更新します。`A` は一覧を絞り込んでいても、全ディレクトリにある更新対象をまとめて更新します。 |
| 4. `Consolidate` | 選択したスキルを `~/.agents/skills/` に移動します。Claude Code のスキルはコピーし、Claude で使う元のスキルを残します。 |
| 5. `Remove` | スペースキーで選択し、`Enter` で対象のパスと影響を受けるリンクを確認します。もう一度 `Enter` を押すと削除します。 |

複数選択に対応する三つの画面では、`/` で名前を絞り込み、`Tab` で全スキルとディレクトリ一覧を切り替えられます。

## 配布元の追跡

まずインストール記録とローカルの Git 情報を調べます。配布元が判明しない場合は、ディレクトリ名と `SKILL.md` に記載された名前の両方で GitHub を検索します。マニフェストは端末内でリポジトリの現行版および過去の版と照合します。一致するリポジトリが複数あれば、スター数の多いものを優先します。

`System skill` はシステム付属と判定したスキルです。詳細画面の `L` で自作のスキルを `Local skill` に設定または解除できます。`No tracked origin` は検索中または未確認を示します。詳細画面で `R` を押すと再試行できます。

<details>
<summary>検索の上限とローカルに保存する情報</summary>

匿名検索では同時に 2 件まで、GitHub トークンを設定すると 3 件まで検索できます。1 件につき 60 秒で、ローカルの手がかりを最大 3 件、インデックスから得た異なる候補を最大 5 件確認します。15 秒経過して候補が見つかっていれば、残りの時間を照合に使います。スキル集の履歴照合には別途 30 秒を使います。未発見や検索中断の記録は再起動後も保持します。

確認済みとするには、内容が一致する `SKILL.md` のインストール先をリポジトリ内で一意に特定できる必要があります。スター数が分かるものを優先し、同数ならリポジトリのフルネームのアルファベット順で選びます。後から確認したスキル集に応じて自動判定の配布元が変わる場合があります。Gitee の配布元を指定する際は `GITEE_TOKEN` を利用できます。`SQUIRREL_HOME` に既存のディレクトリを指定すると、独立したスキル一覧で試せます。

`GH_TOKEN` または `GITHUB_TOKEN` を設定すると GitHub のコード検索も利用します。API が HTTP 403 を返した場合は Git で候補を照合できます。手動で指定した配布元は保持されます。配布元と更新の判定に使う基準は `~/.local/state/squirrel/origins.json` に保存します。

</details>

[リリースノート](https://github.com/jierqiu1204-star/Squirrel/releases) · [製品仕様（簡体字中国語）](../../openspec/specs/skill-manager/spec.md) · [ターミナルデザインの参考にした Mole](https://github.com/tw93/Mole)
