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

- **Lista według agenta** · Na początku zobaczysz wspólny katalog `~/.agents/skills/`, a następnie umiejętności zainstalowane osobno dla Codex, Claude Code, OpenCode i innych agentów na tym komputerze.
- **Rozpoznawanie kolekcji** · Po rozpoznaniu jednej umiejętności ze zbioru Squirrel porównuje pozostałe z tego repozytorium z lokalnymi instalacjami. Każde dopasowanie prowadzi do właściwego podkatalogu.
- **Aktualizacje poszczególnych umiejętności** · Squirrel sprawdza zmiany w plikach danej umiejętności. Możesz zaznaczyć wybrane aktualizacje lub zastosować je dla wszystkich agentów naraz.

## Szybki start

Homebrew i curl działają w systemach macOS i Linux na ARM64 i x64. W systemie Windows 10/11 możesz [zainstalować Squirrel za pomocą programu PowerShell](../../README.md#windows-powershell). Repozytorium jest prywatne. Zaloguj się raz poleceniem `gh auth login --hostname github.com`, korzystając z konta z dostępem do odczytu.

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
```

Jeśli Git poprosi o uwierzytelnienie przy dodawaniu prywatnego repozytorium Homebrew, wykonaj raz `gh auth setup-git --hostname github.com`.

### curl

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

Uruchom polecenia w Bash lub Zsh. Instalator sprawdza sumę SHA-256 archiwum i zapisuje `squ` w `~/.local/bin`. Możesz uruchomić program bezpośrednio poleceniem `~/.local/bin/squ`.

### Zleć instalację agentowi AI

> Użyj mojego zalogowanego konta GitHub, aby odczytać [llms.txt](../../llms.txt) z repozytorium `jierqiu1204-star/Squirrel`. Zainstaluj Squirrel CLI na tym komputerze i sprawdź instalację poleceniem `squ --version`.

## Obsługa

Wpisz `squ`, aby otworzyć menu. Wybierz pozycję strzałkami lub klawiszami od `1` do `5` i naciśnij `Enter`. `Esc` cofa do poprzedniego widoku, a `Q` zamyka program z ekranu głównego.

| Menu | Działanie |
| --- | --- |
| 1. `List` | Naciśnij `/`, aby wyszukać, lub `Enter`, aby zobaczyć ścieżkę i źródło umiejętności. Kolejno naciśnij `C` i `O`, aby zmienić źródło. |
| 2. `Install` | Przenieś lokalną umiejętność do wspólnego katalogu albo zainstaluj ją z adresu GitHub lub Gitee. Jeśli używasz Claude Code, jego katalog również jest dostępny przy instalacji z adresu URL. |
| 3. `Update` | Zaznacz aktualizacje spacją i zastosuj je klawiszem `Enter`. `A` aktualizuje wszystkie dostępne pozycje we wszystkich katalogach, także przy włączonym filtrowaniu. |
| 4. `Consolidate` | Przenieś zaznaczone umiejętności do `~/.agents/skills/`. Umiejętności Claude Code są kopiowane, aby Claude nadal miał dostęp do oryginałów. |
| 5. `Remove` | Zaznacz instalacje spacją. Naciśnij `Enter`, aby sprawdzić ścieżki i powiązane odnośniki, a następnie ponownie `Enter`, aby usunąć zaznaczone pozycje. |

W trzech widokach z wielokrotnym wyborem `/` filtruje po nazwie, a `Tab` przełącza między wszystkimi umiejętnościami a listą katalogów.

## Śledzenie źródeł

Squirrel najpierw sprawdza dane instalacji i lokalne metadane Git. Jeśli źródło pozostaje nieznane, wyszukuje na GitHubie zarówno nazwę katalogu, jak i nazwę zadeklarowaną w `SKILL.md`. Treść manifestu pozostaje na komputerze. Tam jest porównywana z bieżącą i wcześniejszymi wersjami w repozytorium. Spośród potwierdzonych dopasowań pierwszeństwo ma repozytorium z największą liczbą gwiazdek.

`System skill` oznacza rozpoznaną umiejętność systemową. W szczegółach klawisz `L` oznacza własną umiejętność jako `Local skill` lub usuwa to oznaczenie. `No tracked origin` oznacza, że wyszukiwanie trwa lub źródło nadal jest niepotwierdzone. Klawisz `R` w szczegółach ponawia próbę.

<details>
<summary>Limity wyszukiwania i dane lokalne</summary>

W trybie anonimowym mogą trwać jednocześnie maksymalnie dwa wyszukiwania, a z tokenem GitHub maksymalnie trzy. Każde ma 60 sekund na sprawdzenie do trzech lokalnych wskazówek i pięciu różnych kandydatów z indeksu. Jeśli po 15 sekundach indeks zwrócił kandydatów, pozostały czas służy do ich weryfikacji. Historia kolekcji otrzymuje osobne 30 sekund. Informacje o przerwanych i bezowocnych wyszukiwaniach pozostają zapisane po restarcie.

Potwierdzenie wymaga identycznej treści `SKILL.md` w jednej dającej się ustalić ścieżce instalacji. Znana liczba gwiazdek ma pierwszeństwo, a remisy rozstrzyga kolejność alfabetyczna pełnych nazw repozytoriów. Kolekcja potwierdzona później może zastąpić automatyczne dopasowanie. Dla jawnie podanych źródeł Gitee można użyć `GITEE_TOKEN`. Aby wypróbować oddzielny zestaw umiejętności, ustaw `SQUIRREL_HOME` na istniejący katalog.

Ustaw `GH_TOKEN` lub `GITHUB_TOKEN`, aby włączyć wyszukiwanie w kodzie na GitHubie. Gdy API zwróci HTTP 403, Git może zweryfikować znanego kandydata. Źródła ustawione ręcznie są zachowywane. Źródła i dane odniesienia do aktualizacji są zapisywane w `~/.local/state/squirrel/origins.json`.

</details>

[Informacje o wydaniach](https://github.com/jierqiu1204-star/Squirrel/releases) · [Specyfikacja produktu (chiński uproszczony)](../../openspec/specs/skill-manager/spec.md) · [Interfejs terminala inspirowany Mole](https://github.com/tw93/Mole)
