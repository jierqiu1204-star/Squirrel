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

- **Skills nach Agent.** Durchsuche `~/.agents/skills` und die Skill-Verzeichnisse von Codex, Claude Code, Pi und weiteren lokalen Agenten.
- **Sammlungen erkennen** · Sobald Squirrel einen Skill einer Sammlung zuordnet, gleicht es auch die übrigen Skills des Repositorys mit den lokalen Installationen ab. Jeder Treffer verweist auf das zugehörige Unterverzeichnis.
- **Gezielte Updates** · Squirrel prüft Änderungen an den Dateien des einzelnen Skills. Du kannst Updates auswählen oder für alle Agenten auf einmal anwenden.

![Hauptmenü von Squirrel](../assets/squ-home.png)

## Schnellstart

Squirrel unterstützt macOS, Linux und Windows 10/11 auf x64 und ARM64.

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

Führe die Befehle in Bash oder Zsh aus. Das Skript prüft den SHA-256-Wert des Archivs und installiert `squ` in `~/.local/bin`. Von dort kannst du es mit `~/.local/bin/squ` direkt starten.

### Windows PowerShell

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing 'https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.ps1')))
```

Öffne danach ein neues PowerShell- oder Eingabeaufforderungsfenster und führe `squ` aus.

### Installation einem KI-Agenten überlassen

> Lies <https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/llms.txt> und installiere die Squirrel-CLI auf diesem Rechner. Prüfe die Installation mit `squ --version`.

## Bedienung

Starte das Menü mit `squ`. Wähle mit den Pfeiltasten oder `1`–`5` einen Eintrag und öffne ihn mit `Enter`. Mit `Esc` gehst du zurück, mit `Q` beendest du Squirrel im Hauptmenü. Die Abbildungen und Tastenkürzel zeigen den aktuellen Stand von `main`.

| Menü | Bedienung |
| --- | --- |
| 1. `List` | Durchsuche die Skills nach Agent. Mit `/` suchst du nach Namen, mit `Enter` zeigst du Pfad und Quelle an. Drücke `C`, dann `O`, und gib eine neue URL oder `local` ein. |
| 2. `Install` | Einen lokalen Skill in das gemeinsame Verzeichnis verschieben oder einen Skill über eine GitHub- oder Gitee-URL installieren. Ist Claude Code vorhanden, steht bei der URL-Installation auch dessen Verzeichnis zur Wahl. |
| 3. `Update` | Updates mit der Leertaste auswählen und mit `Enter` anwenden. `A` aktualisiert alle verfügbaren Skills in allen Verzeichnissen, auch bei gefilterter Liste. |
| 4. `Consolidate` | Ausgewählte Skills nach `~/.agents/skills/` verschieben. Skills von Claude Code werden kopiert, damit die Originale für Claude verfügbar bleiben. |
| 5. `Remove` | Installationen mit der Leertaste markieren. Mit `Enter` Pfade und betroffene Verknüpfungen prüfen, dann mit einem zweiten `Enter` entfernen. |

In den drei Ansichten mit Mehrfachauswahl filtert `/` nach Namen. `Tab` wechselt zwischen allen Skills und der Verzeichnisliste.

![Skill-Verzeichnisse und Anzahl der Skills pro Agent](../assets/squ-list.png)

## Herkunft von Skills

Squirrel prüft Installationsdaten und lokale Git-Informationen. Bei offenen Quellen sucht es über den Hash von `SKILL.md` im [GitSkills-Index](https://jierqiu1204-star.github.io/squirrel-index/) und bei Bedarf über die Skill-Namen auf GitHub. Die Zuordnung stützt sich auf den aktuellen Verzeichnisbaum oder die Git-Historie. Ein Treffer anhand des Inhalts muss zu genau einem installierbaren Pfad führen.

Die Liste zeigt Quelle, Suchphase oder Fehler. Bei `F Issues` öffnet `F` die offenen Fälle. Drücke `Enter` für Details oder `R`, um die Suche zu wiederholen. In den Details markiert `L` einen ungeklärten Skill als lokal oder hebt die Markierung auf.

Squirrel sucht parallel nach bis zu zwei Quellen, mit GitHub-Codesuche nach bis zu drei. Eine Suche hat ab dem Start 60 Sekunden, die Historie einer Sammlung separat 30 Sekunden. Für authentifizierte Abfragen kann Squirrel `GH_TOKEN`, `GITHUB_TOKEN` oder eine bestehende `gh`-Anmeldung nutzen.
