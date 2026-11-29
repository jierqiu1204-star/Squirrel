<p align="center"><img src="../assets/squirrel.png" width="140" alt="Un écureuil roux tenant un gland"></p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>Un outil en ligne de commande léger pour gérer les skills de vos agents IA, retrouver leur origine et les mettre à jour.</strong><br>
Codex · Claude Code · OpenCode</p>
<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="../../README.zh-CN.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <strong>Français</strong> ·
  <a href="README.pl.md">Polski</a> ·
  <a href="README.pt-BR.md">Português (Brasil)</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.ru.md">Русский</a>
</p>

## Fonctionnalités

- **Inventaire par agent.** Recherchez dans `~/.agents/skills` et dans les répertoires de skills de Codex, Claude Code, Pi et des autres agents locaux.
- **Reconnaissance des collections** · Dès qu’un skill est rattaché à une collection, Squirrel compare les autres skills du dépôt à vos installations. Chaque correspondance pointe vers le bon sous-répertoire.
- **Mises à jour ciblées** · Squirrel vérifie les changements dans les fichiers de chaque skill. Vous pouvez choisir les mises à jour ou les appliquer à tous vos agents en une fois.

![Menu principal de Squirrel](../assets/squ-home.png)

## Démarrage rapide

Squirrel prend en charge macOS, Linux et Windows 10/11 sur x64 et ARM64.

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

Dans Bash ou Zsh, le script vérifie l’empreinte SHA-256 de l’archive puis installe `squ` dans `~/.local/bin`. Vous pouvez le lancer directement avec `~/.local/bin/squ`.

### Windows PowerShell

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing 'https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.ps1')))
```

Ouvrez ensuite une nouvelle fenêtre PowerShell ou Invite de commandes et lancez `squ`.

### Confier l’installation à un agent IA

> Lis <https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/llms.txt> et installe la CLI de Squirrel sur cette machine. Vérifie l’installation avec `squ --version`.

## Utilisation

Lancez `squ` pour ouvrir le menu. Choisissez une action avec les flèches ou les touches `1` à `5`, puis appuyez sur `Enter`. `Esc` permet de revenir en arrière et `Q` de quitter depuis l’accueil. Les captures et les raccourcis correspondent à la branche `main` actuelle.

| Menu | Utilisation |
| --- | --- |
| 1. `List` | Parcourez les skills par agent. Utilisez `/` pour chercher par nom et `Enter` pour afficher le chemin et l’origine. Appuyez sur `C`, puis sur `O`, pour saisir une URL ou `local`. |
| 2. `Install` | Déplacez un skill local dans le répertoire partagé ou installez-le depuis une URL GitHub ou Gitee. Si Claude Code est présent, vous pouvez aussi choisir son répertoire comme destination pour une URL. |
| 3. `Update` | Sélectionnez les mises à jour avec la barre d’espace et appliquez-les avec `Enter`. `A` met à jour tous les skills concernés dans tous les répertoires, même si la liste est filtrée. |
| 4. `Consolidate` | Déplacez les skills sélectionnés vers `~/.agents/skills/`. Ceux de Claude Code sont copiés pour que Claude conserve les originaux. |
| 5. `Remove` | Marquez les installations avec la barre d’espace. Appuyez sur `Enter` pour examiner les chemins et les liens concernés, puis à nouveau sur `Enter` pour les supprimer. |

Dans les trois vues à sélection multiple, `/` filtre par nom et `Tab` passe de l’ensemble des skills à la liste des répertoires.

![Répertoires et nombre de skills par agent](../assets/squ-list.png)

## Suivi des origines

Squirrel consulte les données d’installation et les informations Git locales. Si l’origine reste à déterminer, il cherche le hash de `SKILL.md` dans l’[index GitSkills](https://jierqiu1204-star.github.io/squirrel-index/), puis les noms du skill sur GitHub au besoin. Il vérifie l’arborescence actuelle ou l’historique Git. Une correspondance de contenu doit mener à un seul chemin installable.

La liste affiche l’origine, l’étape de recherche ou l’erreur. Quand `F Issues` apparaît, appuyez sur `F` pour voir les cas en suspens, sur `Enter` pour les détails ou sur `R` pour relancer la recherche. Dans les détails, `L` permet de marquer comme local un skill dont l’origine est inconnue ou de retirer cette marque.

Squirrel mène jusqu’à deux recherches en parallèle, ou trois avec la recherche de code GitHub. Chaque recherche dispose de 60 secondes à partir de son démarrage. L’historique d’une collection dispose de 30 secondes à part. Les requêtes authentifiées peuvent utiliser `GH_TOKEN`, `GITHUB_TOKEN` ou une session `gh` déjà ouverte.
