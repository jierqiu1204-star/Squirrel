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

- **에이전트별 검색** · 로컬 `~/.agents/skills`와 Codex, Claude Code, Pi 등 각 에이전트의 스킬 디렉터리를 검색합니다.
- **스킬 모음 대조** · 모음에 속한 스킬 하나의 출처를 확인하면 같은 저장소의 다른 스킬도 로컬 스킬과 대조합니다. 일치하는 스킬은 각각의 하위 디렉터리에 연결합니다.
- **스킬 단위 업데이트** · 각 스킬의 파일이 바뀌었는지 확인합니다. 필요한 항목만 고르거나 모든 에이전트의 업데이트를 한 번에 적용할 수 있습니다.

![Squirrel 메인 메뉴](../assets/squ-home.png)

## 빠른 시작

Squirrel은 macOS, Linux, Windows 10/11에서 x64와 ARM64를 지원합니다.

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

Bash 또는 Zsh에서 실행하세요. 설치 스크립트가 압축 파일의 SHA-256을 확인한 뒤 `~/.local/bin`에 `squ`를 설치합니다. `~/.local/bin/squ`로 바로 실행할 수 있습니다.

### Windows PowerShell

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing 'https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/install.ps1')))
```

설치가 끝나면 새 PowerShell 또는 명령 프롬프트를 열고 `squ`를 실행하세요.

### AI 에이전트에게 설치 맡기기

> <https://raw.githubusercontent.com/jierqiu1204-star/Squirrel/main/llms.txt>를 읽고 이 컴퓨터에 Squirrel CLI를 설치해 줘. `squ --version`으로 확인해 줘.

## 사용법

`squ`를 실행해 메뉴를 엽니다. 방향키나 `1`–`5`로 항목을 고른 뒤 `Enter`를 누르세요. `Esc`는 뒤로 가기이며, 첫 화면에서 `Q`를 누르면 종료합니다. 아래 화면과 단축키는 현재 `main` 브랜치를 기준으로 합니다.

| 메뉴 | 사용 방법 |
| --- | --- |
| 1. `List` | 에이전트별로 스킬을 둘러봅니다. `/`로 이름을 검색하고 `Enter`로 경로와 출처를 확인합니다. `C`, `O`를 차례로 누른 뒤 새 URL 또는 `local`을 입력합니다. |
| 2. `Install` | 로컬 스킬을 공유 디렉터리로 옮기거나 GitHub 또는 Gitee URL로 설치합니다. Claude Code가 있으면 URL로 설치할 때 해당 디렉터리도 고를 수 있습니다. |
| 3. `Update` | 스페이스바로 항목을 고르고 `Enter`로 업데이트합니다. 목록을 필터링한 상태에서도 `A`를 누르면 모든 디렉터리의 업데이트를 적용합니다. |
| 4. `Consolidate` | 선택한 스킬을 `~/.agents/skills/`로 옮깁니다. Claude Code의 스킬은 복사해 Claude가 원본을 계속 사용할 수 있게 합니다. |
| 5. `Remove` | 스페이스바로 선택하고 `Enter`로 경로와 영향을 받는 링크를 확인합니다. `Enter`를 다시 누르면 삭제합니다. |

여러 항목을 고를 수 있는 세 화면에서는 `/`로 이름을 검색하고 `Tab`으로 전체 스킬과 디렉터리 목록 사이를 전환할 수 있습니다.

![에이전트별 스킬 디렉터리와 개수](../assets/squ-list.png)

## 출처 추적

Squirrel은 설치 기록과 로컬 Git 정보를 확인합니다. 출처를 알 수 없으면 `SKILL.md` 해시를 [GitSkills 인덱스](https://jierqiu1204-star.github.io/squirrel-index/)에서 조회하고, 필요하면 GitHub에서 스킬 이름을 검색합니다. 현재 트리나 Git 이력에서 검증하며, 내용이 일치하는 경우 설치 가능한 경로가 하나로 정해져야 합니다.

목록에는 출처, 검색 단계 또는 오류가 표시됩니다. `F Issues`가 보이면 `F`로 확인되지 않은 항목을 보고 `Enter`로 상세 정보를 엽니다. `R`을 누르면 다시 검색합니다. 상세 화면에서 `L`로 출처가 확인되지 않은 스킬을 로컬로 표시하거나 표시를 해제할 수 있습니다.

출처 검색은 동시에 최대 2개, GitHub 코드 검색을 사용할 수 있으면 최대 3개까지 진행합니다. 각각 시작 후 60초 동안 검색하며 스킬 모음의 이력 확인에는 별도로 30초를 씁니다. 인증이 필요한 요청에는 `GH_TOKEN`, `GITHUB_TOKEN` 또는 로그인한 `gh`를 사용할 수 있습니다.
