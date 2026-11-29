<p align="center"><img src="../assets/squirrel.png" width="140" alt="도토리를 안고 있는 붉은 다람쥐"></p>
<h1 align="center">Squirrel</h1>
<p align="center"><strong>AI 코딩 에이전트의 스킬을 관리하고 출처를 추적하며 업데이트하는 가벼운 CLI입니다.</strong><br>
Codex · Claude Code · OpenCode</p>
<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="../../README.zh-CN.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <strong>한국어</strong> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.pl.md">Polski</a> ·
  <a href="README.pt-BR.md">Português (Brasil)</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.ru.md">Русский</a>
</p>

## 주요 기능

- **에이전트별 목록** · 공유 디렉터리 `~/.agents/skills/`를 먼저 보여 준 뒤, 이 컴퓨터의 Codex, Claude Code, OpenCode 등 각 에이전트에 설치된 스킬을 보여 줍니다.
- **스킬 모음 대조** · 모음에 속한 스킬 하나의 출처를 확인하면 같은 저장소의 다른 스킬도 로컬 스킬과 대조합니다. 일치하는 스킬은 각각의 하위 디렉터리에 연결합니다.
- **스킬 단위 업데이트** · 각 스킬의 파일이 바뀌었는지 확인합니다. 필요한 항목만 고르거나 모든 에이전트의 업데이트를 한 번에 적용할 수 있습니다.

## 빠른 시작

Homebrew와 curl은 macOS 및 Linux의 ARM64와 x64를 지원합니다. Windows 10/11에서는 [PowerShell로 Squirrel을 설치](../../README.md#windows-powershell)하세요. 비공개 저장소이므로 먼저 읽기 권한이 있는 계정으로 `gh auth login --hostname github.com`을 실행하세요.

### Homebrew

```sh
brew tap jierqiu1204-star/squirrel https://github.com/jierqiu1204-star/Squirrel.git
HOMEBREW_GITHUB_API_TOKEN="$(gh auth token --hostname github.com)" brew install jierqiu1204-star/squirrel/squ
```

비공개 tap을 추가할 때 Git 인증을 요구하면 `gh auth setup-git --hostname github.com`을 한 번 실행하세요.

### curl

```sh
set -o pipefail
curl -fsSL "$(gh api repos/jierqiu1204-star/Squirrel/contents/install.sh --jq .download_url)" | sh
```

Bash 또는 Zsh에서 실행하세요. 설치 스크립트가 압축 파일의 SHA-256을 확인한 뒤 `~/.local/bin`에 `squ`를 설치합니다. `~/.local/bin/squ`로 바로 실행할 수 있습니다.

### AI 에이전트에게 설치 맡기기

> 로그인된 내 GitHub 계정으로 `jierqiu1204-star/Squirrel` 저장소의 [llms.txt](../../llms.txt) 파일을 읽고 이 컴퓨터에 Squirrel CLI를 설치해 줘. 설치가 끝나면 `squ --version`으로 확인해 줘.

## 사용법

`squ`를 실행해 메뉴를 엽니다. 방향키나 `1`–`5`로 항목을 고른 뒤 `Enter`를 누르세요. `Esc`는 뒤로 가기이며, 첫 화면에서 `Q`를 누르면 종료합니다.

| 메뉴 | 사용 방법 |
| --- | --- |
| 1. `List` | `/`로 검색하고 `Enter`로 스킬의 로컬 경로와 출처를 확인합니다. `C`, `O`를 차례로 누르면 출처를 변경합니다. |
| 2. `Install` | 로컬 스킬을 공유 디렉터리로 옮기거나 GitHub 또는 Gitee URL로 설치합니다. Claude Code가 있으면 URL로 설치할 때 해당 디렉터리도 고를 수 있습니다. |
| 3. `Update` | 스페이스바로 항목을 고르고 `Enter`로 업데이트합니다. 목록을 필터링한 상태에서도 `A`를 누르면 모든 디렉터리의 업데이트를 적용합니다. |
| 4. `Consolidate` | 선택한 스킬을 `~/.agents/skills/`로 옮깁니다. Claude Code의 스킬은 복사해 Claude가 원본을 계속 사용할 수 있게 합니다. |
| 5. `Remove` | 스페이스바로 선택하고 `Enter`로 경로와 영향을 받는 링크를 확인합니다. `Enter`를 다시 누르면 삭제합니다. |

여러 항목을 고를 수 있는 세 화면에서는 `/`로 이름을 검색하고 `Tab`으로 전체 스킬과 디렉터리 목록 사이를 전환할 수 있습니다.

## 출처 추적

먼저 설치 기록과 로컬 Git 정보를 확인합니다. 출처를 알아내지 못하면 설치 디렉터리 이름과 `SKILL.md`에 선언된 이름으로 GitHub를 검색합니다. 매니페스트 내용은 로컬에서 저장소의 현재 버전 및 과거 버전과 대조합니다. 일치가 확인된 저장소가 여러 개라면 별이 가장 많은 곳을 우선합니다.

`System skill`은 시스템 스킬로 확인된 항목입니다. 상세 화면에서 `L`을 누르면 직접 작성한 스킬을 `Local skill`로 표시하거나 표시를 해제합니다. `No tracked origin`은 찾는 중이거나 아직 출처가 확인되지 않았다는 뜻입니다. 상세 화면에서 `R`로 다시 시도할 수 있습니다.

<details>
<summary>검색 한도와 로컬 기록</summary>

익명 검색은 동시에 두 항목까지, GitHub 토큰을 설정하면 세 항목까지 검색합니다. 항목마다 60초 동안 로컬 단서 3개와 색인에서 찾은 서로 다른 후보 5개까지 확인합니다. 15초가 지난 시점에 후보가 있으면 남은 시간은 검증에 씁니다. 스킬 모음의 이력 확인에는 별도로 30초를 씁니다. 찾지 못했거나 중단된 검색의 기록은 재시작 후에도 남습니다.

`SKILL.md`의 내용이 일치하고 설치 가능한 경로를 하나로 특정할 수 있어야 검증이 완료됩니다. 별 수를 아는 저장소를 우선하며 동률이면 저장소 전체 이름의 알파벳순으로 정합니다. 나중에 검증한 스킬 모음이 자동으로 선택한 출처를 대체할 수 있습니다. Gitee 출처를 지정할 때는 `GITEE_TOKEN`을 쓸 수 있습니다. `SQUIRREL_HOME`을 기존 디렉터리로 설정하면 별도 스킬 목록으로 시험할 수 있습니다.

`GH_TOKEN` 또는 `GITHUB_TOKEN`을 설정하면 GitHub 코드 검색도 사용합니다. API가 HTTP 403을 반환하면 Git으로 후보를 검증할 수 있습니다. 직접 지정한 출처는 유지합니다. 출처와 업데이트 판단 기준은 `~/.local/state/squirrel/origins.json`에 저장합니다.

</details>

[릴리스 노트](https://github.com/jierqiu1204-star/Squirrel/releases) · [제품 명세(중국어 간체)](../../openspec/specs/skill-manager/spec.md) · [터미널 디자인에 영감을 준 Mole](https://github.com/tw93/Mole)
