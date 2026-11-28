<p align="center"><img src="../assets/squirrel.png" width="140" alt="Ein rotes Eichhörnchen mit einer Eichel"></p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>Ein schlankes Kommandozeilenwerkzeug, um Skills für KI-Agenten zu verwalten, ihre Herkunft zu ermitteln und sie zu aktualisieren.</strong><br>
Codex · Claude Code · OpenCode</p>
<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="../../README.zh-CN.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <strong>Deutsch</strong> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.pl.md">Polski</a> ·
  <a href="README.pt-BR.md">Português (Brasil)</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.ru.md">Русский</a>
</p>

## Funktionen

- **Skills nach Agent** · Die Liste beginnt mit dem gemeinsamen Verzeichnis `~/.agents/skills/`. Darunter stehen die eigenen Skills von Codex, Claude Code, OpenCode und weiteren lokal vorhandenen Agenten.
- **Sammlungen erkennen** · Sobald Squirrel einen Skill einer Sammlung zuordnet, gleicht es auch die übrigen Skills des Repositorys mit den lokalen Installationen ab. Jeder Treffer verweist auf das zugehörige Unterverzeichnis.
- **Gezielte Updates** · Squirrel prüft Änderungen an den Dateien des einzelnen Skills. Du kannst Updates auswählen oder für alle Agenten auf einmal anwenden.

## Schnellstart

Homebrew und curl unterstützen macOS und Linux auf ARM64 und x64. Unter Windows 10/11 kannst du [Squirrel mit PowerShell installieren](../../README.md#windows-powershell). Melde dich für dieses private Repository einmal mit `gh auth login --hostname github.com` über ein Konto mit Lesezugriff an.

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
```

Falls Git beim Hinzufügen des privaten Taps nach Zugangsdaten fragt, führe einmal `gh auth setup-git --hostname github.com` aus.

### curl

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

Führe die Befehle in Bash oder Zsh aus. Das Skript prüft den SHA-256-Wert des Archivs und installiert `squ` in `~/.local/bin`. Von dort kannst du es mit `~/.local/bin/squ` direkt starten.

### Installation einem KI-Agenten überlassen

> Lies mit meinem angemeldeten GitHub-Konto die Datei [llms.txt](../../llms.txt) im Repository `jierqiu1204-star/Squirrel`. Installiere das Squirrel-CLI auf diesem Rechner und prüfe die Installation mit `squ --version`.

## Bedienung

Starte das Menü mit `squ`. Wähle mit den Pfeiltasten oder `1`–`5` einen Eintrag und öffne ihn mit `Enter`. Mit `Esc` gehst du zurück, mit `Q` beendest du Squirrel im Hauptmenü.

| Menü | Bedienung |
| --- | --- |
| 1. `List` | Mit `/` suchen, mit `Enter` Pfad und Herkunft des Skills anzeigen. Drücke nacheinander `C` und `O`, um die Quelle zu ändern. |
| 2. `Install` | Einen lokalen Skill in das gemeinsame Verzeichnis verschieben oder einen Skill über eine GitHub- oder Gitee-URL installieren. Ist Claude Code vorhanden, steht bei der URL-Installation auch dessen Verzeichnis zur Wahl. |
| 3. `Update` | Updates mit der Leertaste auswählen und mit `Enter` anwenden. `A` aktualisiert alle verfügbaren Skills in allen Verzeichnissen, auch bei gefilterter Liste. |
| 4. `Consolidate` | Ausgewählte Skills nach `~/.agents/skills/` verschieben. Skills von Claude Code werden kopiert, damit die Originale für Claude verfügbar bleiben. |
| 5. `Remove` | Installationen mit der Leertaste markieren. Mit `Enter` Pfade und betroffene Verknüpfungen prüfen, dann mit einem zweiten `Enter` entfernen. |

In den drei Ansichten mit Mehrfachauswahl filtert `/` nach Namen. `Tab` wechselt zwischen allen Skills und der Verzeichnisliste.

## Herkunft von Skills

Squirrel prüft zuerst die Installationsdaten und die lokalen Git-Metadaten. Bei offener Herkunft sucht es auf GitHub sowohl nach dem Verzeichnisnamen als auch nach dem in `SKILL.md` angegebenen Namen. Der Inhalt des Manifests bleibt auf dem Rechner und wird dort mit aktuellen und früheren Versionen im Repository verglichen. Bei mehreren bestätigten Treffern hat das Repository mit den meisten Sternen Vorrang.

`System skill` kennzeichnet einen erkannten System-Skill. In der Detailansicht kannst du einen eigenen Skill mit `L` als `Local skill` markieren oder die Markierung aufheben. `No tracked origin` bedeutet, dass die Suche noch läuft oder die Herkunft offen ist. Mit `R` kannst du die Suche dort wiederholen.

<details>
<summary>Suchgrenzen und lokale Daten</summary>

Bei anonymer Suche laufen bis zu zwei Suchvorgänge gleichzeitig, mit einem GitHub-Token bis zu drei. Jeder hat 30 Sekunden für bis zu drei lokale Hinweise und fünf verschiedene Kandidaten aus dem Index. Sind nach 15 Sekunden Kandidaten vorhanden, bleibt die restliche Zeit für die Überprüfung. Für den Verlauf einer Sammlung stehen weitere 30 Sekunden zur Verfügung. Erfolglose und unterbrochene Suchen bleiben über Neustarts hinweg gespeichert.

Zur Bestätigung müssen der Inhalt von `SKILL.md` und ein eindeutiger installierbarer Pfad zusammenpassen. Bekannte Sternzahlen haben Vorrang, bei Gleichstand entscheidet der vollständige Repositoryname in alphabetischer Reihenfolge. Eine später bestätigte Sammlung kann eine automatische Zuordnung ersetzen. Für explizite Gitee-Quellen lässt sich `GITEE_TOKEN` verwenden. Setze `SQUIRREL_HOME` auf ein bestehendes Verzeichnis, um mit einem separaten Bestand zu arbeiten.

Mit `GH_TOKEN` oder `GITHUB_TOKEN` wird auch die GitHub-Codesuche genutzt. Bei HTTP 403 kann Git einen bekannten Kandidaten prüfen. Manuell festgelegte Quellen bleiben erhalten. Quellen und Vergleichsstände für Updates stehen in `~/.local/state/squirrel/origins.json`.

</details>

[Versionshinweise](https://github.com/jierqiu1204-star/Squirrel/releases) · [Produktspezifikation (vereinfachtes Chinesisch)](../../openspec/specs/skill-manager/spec.md) · [Terminaldesign inspiriert von Mole](https://github.com/tw93/Mole)
