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

- **Inventaire par agent** · Le répertoire partagé `~/.agents/skills/` apparaît en premier, suivi des skills propres à Codex, Claude Code, OpenCode et aux autres agents présents sur la machine.
- **Reconnaissance des collections** · Dès qu’un skill est rattaché à une collection, Squirrel compare les autres skills du dépôt à vos installations. Chaque correspondance pointe vers le bon sous-répertoire.
- **Mises à jour ciblées** · Squirrel vérifie les changements dans les fichiers de chaque skill. Vous pouvez choisir les mises à jour ou les appliquer à tous vos agents en une fois.

## Démarrage rapide

Homebrew et curl prennent en charge macOS et Linux sur ARM64 et x64. Sous Windows 10/11, [installez Squirrel avec PowerShell](../../README.md#windows-powershell). Le dépôt est privé. Connectez-vous une première fois avec `gh auth login --hostname github.com` en utilisant un compte qui dispose d’un accès en lecture.

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
```

Si Git demande des identifiants lors de l’ajout du tap privé, exécutez une fois `gh auth setup-git --hostname github.com`.

### curl

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

Dans Bash ou Zsh, le script vérifie l’empreinte SHA-256 de l’archive puis installe `squ` dans `~/.local/bin`. Vous pouvez le lancer directement avec `~/.local/bin/squ`.

### Confier l’installation à un agent IA

> Utilise mon compte GitHub déjà connecté pour lire [llms.txt](../../llms.txt) dans le dépôt `jierqiu1204-star/Squirrel`. Installe Squirrel en ligne de commande sur cette machine et vérifie l’installation avec `squ --version`.

## Utilisation

Lancez `squ` pour ouvrir le menu. Choisissez une action avec les flèches ou les touches `1` à `5`, puis appuyez sur `Enter`. `Esc` permet de revenir en arrière et `Q` de quitter depuis l’accueil.

| Menu | Utilisation |
| --- | --- |
| 1. `List` | Recherchez avec `/` et affichez le chemin et l’origine d’un skill avec `Enter`. Appuyez successivement sur `C` puis `O` pour changer son origine. |
| 2. `Install` | Déplacez un skill local dans le répertoire partagé ou installez-le depuis une URL GitHub ou Gitee. Si Claude Code est présent, vous pouvez aussi choisir son répertoire comme destination pour une URL. |
| 3. `Update` | Sélectionnez les mises à jour avec la barre d’espace et appliquez-les avec `Enter`. `A` met à jour tous les skills concernés dans tous les répertoires, même si la liste est filtrée. |
| 4. `Consolidate` | Déplacez les skills sélectionnés vers `~/.agents/skills/`. Ceux de Claude Code sont copiés pour que Claude conserve les originaux. |
| 5. `Remove` | Marquez les installations avec la barre d’espace. Appuyez sur `Enter` pour examiner les chemins et les liens concernés, puis à nouveau sur `Enter` pour les supprimer. |

Dans les trois vues à sélection multiple, `/` filtre par nom et `Tab` passe de l’ensemble des skills à la liste des répertoires.

## Suivi des origines

Squirrel consulte d’abord les traces d’installation et les métadonnées Git locales. Si l’origine reste inconnue, il cherche sur GitHub à la fois le nom du répertoire et celui déclaré dans `SKILL.md`. Le manifeste reste sur votre machine, où son contenu est comparé aux versions actuelles et passées du dépôt. Entre plusieurs correspondances vérifiées, Squirrel privilégie le dépôt qui a le plus d’étoiles.

`System skill` désigne un skill système reconnu. Dans la vue détaillée, la touche `L` permet de marquer un skill personnel comme `Local skill` ou de retirer cette marque. `No tracked origin` indique une recherche en cours ou une origine encore incertaine. Appuyez sur `R` dans cette vue pour réessayer.

<details>
<summary>Limites de recherche et données locales</summary>

La recherche anonyme lance jusqu’à deux recherches en parallèle, et jusqu’à trois avec un jeton GitHub. Chacune dispose de 60 secondes pour vérifier jusqu’à trois indices locaux et cinq candidats distincts issus de l’index. Après 15 secondes, si l’index a fourni des candidats, le temps restant sert à les vérifier. L’historique d’une collection dispose de 30 secondes supplémentaires. Les recherches interrompues ou sans résultat restent en mémoire au redémarrage.

La vérification exige un `SKILL.md` identique à un emplacement d’installation unique. Les nombres d’étoiles connus sont prioritaires. En cas d’égalité, l’ordre alphabétique du nom complet du dépôt tranche. Une collection vérifiée ultérieurement peut remplacer une attribution automatique. Les origines Gitee explicites acceptent `GITEE_TOKEN`. Pour tester un inventaire isolé, faites pointer `SQUIRREL_HOME` vers un répertoire existant.

Définissez `GH_TOKEN` ou `GITHUB_TOKEN` pour inclure la recherche de code sur GitHub. Si l’API renvoie HTTP 403, Git peut vérifier un candidat connu. Les origines choisies manuellement sont conservées. Les origines et les références servant aux mises à jour sont enregistrées dans `~/.local/state/squirrel/origins.json`.

</details>

[Notes de version](https://github.com/jierqiu1204-star/Squirrel/releases) · [Spécification du produit (chinois simplifié)](../../openspec/specs/skill-manager/spec.md) · [Interface du terminal inspirée de Mole](https://github.com/tw93/Mole)
