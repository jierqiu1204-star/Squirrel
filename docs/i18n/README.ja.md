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

- **エージェント別に検索** · `~/.agents/skills` と Codex、Claude Code、Pi などのローカルエージェントのスキルディレクトリを検索できます。
- **スキル集をまとめて照合** · スキル集に含まれる一つを特定すると、同じリポジトリのほかのスキルもローカルのものと照合し、一致したスキルをそれぞれのサブディレクトリに紐づけます。
- **スキル単位で更新** · 各スキルのファイルに変更があるかを確認します。更新対象を選ぶことも、全エージェントのスキルをまとめて更新することもできます。

![Squirrel のメインメニュー](../assets/squ-home.png)

## クイックスタート

Squirrel は macOS、Linux、Windows 10/11 の x64 と ARM64 に対応しています。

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

Bash または Zsh で実行します。インストーラーはアーカイブの SHA-256 を検証し、`squ` を `~/.local/bin` に配置します。`~/.local/bin/squ` で直接起動できます。

### Windows PowerShell

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing 'https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.ps1')))
```

インストール後、新しい PowerShell またはコマンドプロンプトを開いて `squ` を実行します。

### AI エージェントにインストールを依頼

> <https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/llms.txt> を読んで、この端末に Squirrel CLI をインストールしてください。`squ --version` で確認してください。

## 使い方

`squ` でメニューを開きます。矢印キーまたは `1`～`5` で項目を選び、`Enter` で開きます。`Esc` で戻り、ホーム画面で `Q` を押すと終了します。 画面とショートカットは現在の `main` ブランチのものです。

| メニュー | 操作 |
| --- | --- |
| 1. `List` | エージェント別に一覧を表示します。`/` で名前を検索し、`Enter` でパスと配布元を表示します。`C`、`O` の順に押して、新しい URL または `local` を入力します。 |
| 2. `Install` | ローカルのスキルを共有ディレクトリに移動するか、GitHub や Gitee の URL からインストールします。Claude Code があれば、そのディレクトリも URL からのインストール先に選べます。 |
| 3. `Update` | スペースキーで選択し、`Enter` で更新します。`A` は一覧を絞り込んでいても、全ディレクトリにある更新対象をまとめて更新します。 |
| 4. `Consolidate` | 選択したスキルを `~/.agents/skills/` に移動します。Claude Code のスキルはコピーし、Claude で使う元のスキルを残します。 |
| 5. `Remove` | スペースキーで選択し、`Enter` で対象のパスと影響を受けるリンクを確認します。もう一度 `Enter` を押すと削除します。 |

複数選択に対応する三つの画面では、`/` で名前を絞り込み、`Tab` で全スキルとディレクトリ一覧を切り替えられます。

![エージェント別のスキルディレクトリと件数](../assets/squ-list.png)

## 配布元の追跡

Squirrel はインストール記録とローカル Git の情報を確認します。配布元が未確定なら、`SKILL.md` のハッシュを [GitSkills インデックス](https://jierqiu1204-star.github.io/squirrel-index/)で調べ、必要に応じて GitHub でスキル名を検索します。現在のツリーまたは Git 履歴で照合し、内容の一致に基づく紐づけにはインストール可能なパスが一つに定まることが必要です。

一覧には配布元、検索段階、またはエラーが表示されます。`F Issues` が表示されたら、`F` で未解決の項目を表示し、`Enter` で詳細を確認できます。`R` で再検索します。詳細画面では `L` で配布元が未確定のスキルをローカルとして登録したり、登録を解除したりできます。

同時に検索するのは最大 2 件、GitHub のコード検索が使える場合は最大 3 件です。1 件につき開始後 60 秒、スキル集の履歴照合には別途 30 秒を使います。認証が必要な照会には `GH_TOKEN`、`GITHUB_TOKEN`、またはログイン済みの `gh` を使用できます。
