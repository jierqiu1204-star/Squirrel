<p align="center"><img src="../assets/squirrel.png" width="140" alt="Ruda wiewiórka z żołędziem"></p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>Lekkie narzędzie wiersza poleceń do zarządzania umiejętnościami agentów AI, ustalania ich pochodzenia i aktualizacji.</strong><br>
Codex · Claude Code · OpenCode</p>
<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="../../README.zh-CN.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <strong>Polski</strong> ·
  <a href="README.pt-BR.md">Português (Brasil)</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.ru.md">Русский</a>
</p>

## Możliwości

- **Lista według agenta.** Przeszukuj `~/.agents/skills` oraz katalogi umiejętności Codex, Claude Code, Pi i pozostałych lokalnych agentów.
- **Rozpoznawanie kolekcji** · Po rozpoznaniu jednej umiejętności ze zbioru Squirrel porównuje pozostałe z tego repozytorium z lokalnymi instalacjami. Każde dopasowanie prowadzi do właściwego podkatalogu.
- **Aktualizacje poszczególnych umiejętności** · Squirrel sprawdza zmiany w plikach danej umiejętności. Możesz zaznaczyć wybrane aktualizacje lub zastosować je dla wszystkich agentów naraz.

![Menu główne Squirrel](../assets/squ-home.png)

## Szybki start

Squirrel obsługuje macOS, Linux i Windows 10/11 na x64 i ARM64.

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

Uruchom polecenia w Bash lub Zsh. Instalator sprawdza sumę SHA-256 archiwum i zapisuje `squ` w `~/.local/bin`. Możesz uruchomić program bezpośrednio poleceniem `~/.local/bin/squ`.

### Windows PowerShell

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing 'https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.ps1')))
```

Po instalacji otwórz nowe okno PowerShell lub wiersza polecenia i uruchom `squ`.

### Zleć instalację agentowi AI

> Przeczytaj <https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/llms.txt> i zainstaluj Squirrel CLI na tym komputerze. Sprawdź instalację poleceniem `squ --version`.

## Obsługa

Wpisz `squ`, aby otworzyć menu. Wybierz pozycję strzałkami lub klawiszami od `1` do `5` i naciśnij `Enter`. `Esc` cofa do poprzedniego widoku, a `Q` zamyka program z ekranu głównego. Zrzuty i skróty odpowiadają aktualnej gałęzi `main`.

| Menu | Działanie |
| --- | --- |
| 1. `List` | Przeglądaj umiejętności według agenta. Użyj `/`, aby szukać po nazwie, i `Enter`, aby zobaczyć ścieżkę oraz źródło. Naciśnij `C`, potem `O`, aby podać nowy URL lub wpisać `local`. |
| 2. `Install` | Przenieś lokalną umiejętność do wspólnego katalogu albo zainstaluj ją z adresu GitHub lub Gitee. Jeśli używasz Claude Code, jego katalog również jest dostępny przy instalacji z adresu URL. |
| 3. `Update` | Zaznacz aktualizacje spacją i zastosuj je klawiszem `Enter`. `A` aktualizuje wszystkie dostępne pozycje we wszystkich katalogach, także przy włączonym filtrowaniu. |
| 4. `Consolidate` | Przenieś zaznaczone umiejętności do `~/.agents/skills/`. Umiejętności Claude Code są kopiowane, aby Claude nadal miał dostęp do oryginałów. |
| 5. `Remove` | Zaznacz instalacje spacją. Naciśnij `Enter`, aby sprawdzić ścieżki i powiązane odnośniki, a następnie ponownie `Enter`, aby usunąć zaznaczone pozycje. |

W trzech widokach z wielokrotnym wyborem `/` filtruje po nazwie, a `Tab` przełącza między wszystkimi umiejętnościami a listą katalogów.

![Katalogi i liczba umiejętności według agenta](../assets/squ-list.png)

## Śledzenie źródeł

Squirrel sprawdza dane instalacji oraz lokalne informacje Git. Gdy źródło pozostaje nieznane, szuka skrótu pliku `SKILL.md` w [indeksie GitSkills](https://jierqiu1204-star.github.io/squirrel-index/), a w razie potrzeby nazw umiejętności na GitHubie. Weryfikuje aktualne drzewo lub historię Git. Zgodność treści musi wskazywać jedną ścieżkę możliwą do zainstalowania.

Lista pokazuje źródło, etap wyszukiwania lub błąd. Gdy pojawi się `F Issues`, naciśnij `F`, aby zobaczyć nierozstrzygnięte pozycje, `Enter`, aby zobaczyć szczegóły, lub `R`, aby ponowić wyszukiwanie. W szczegółach `L` pozwala oznaczyć umiejętność o nieustalonym źródle jako lokalną lub usunąć oznaczenie.

Squirrel prowadzi jednocześnie do dwóch wyszukiwań pochodzenia albo do trzech z wyszukiwaniem w kodzie GitHuba. Każde trwa do 60 sekund od uruchomienia. Historia kolekcji ma osobny limit 30 sekund. Do zapytań wymagających uwierzytelnienia można użyć `GH_TOKEN`, `GITHUB_TOKEN` lub zalogowanego `gh`.
