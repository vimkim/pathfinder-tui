<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/readme/hero-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/readme/hero-light.svg">
    <img src="./assets/readme/hero-light.svg" width="100%" alt="pathfinder-tui (pafi): 경로와 내용으로 파일을 거르고 path:line 참조를 복사하는 터미널 UI">
  </picture>
</p>

<p align="center"><a href="./README.md">English</a> · <strong>한국어</strong></p>

`pafi`는 파일 경로, 디렉터리 경로, `path:line` 참조를 찾아 클립보드로 복사하는 터미널 UI입니다. AI 코딩 에이전트에게 줄 프롬프트에 붙여 넣을 참조를 모을 때 씁니다. 경로 일부와 파일 내용 일부를 입력칸 두 개에 나눠 치면 입력할 때마다 목록이 좁혀집니다.

## 동작 방식

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/readme/how-it-works-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/readme/how-it-works-light.svg">
    <img src="./assets/readme/how-it-works-light.svg" width="100%" alt="pafi 데이터 흐름: 필터 입력, 검색 워커, 경로 매칭과 내용 스캔, 결과 목록, 그리고 클립보드, 미리보기, 에디터">
  </picture>
</p>

필터 입력칸에 글자를 칠 때마다 30 ms 뒤에 검색이 잡히고 백그라운드 워커는 가장 최근 쿼리만 실행합니다. 워커는 `ignore` 크레이트로 폴더를 병렬로 훑습니다. 숨김 파일과 gitignore 대상은 기본으로 건너뛰고 각 상대 경로를 경로 필터와 비교합니다. 내용 필터가 있으면 남은 텍스트 파일을 한 줄씩 읽어 `path:line` 결과를 돌려줍니다.

결과 목록에는 최대 2000개가 담깁니다. 미리보기 창은 선택한 항목을 구문 강조해서 보여 줍니다. `Enter`를 누르면 선택한 참조를 OSC 52 시퀀스로 터미널에 쓰고 `Ctrl-J`를 누르면 `$VISUAL`이나 `$EDITOR`로 해당 줄을 엽니다.

## 빠른 시작

```sh
git clone https://github.com/vimkim/pathfinder-tui
cd pathfinder-tui
just sync
```

`just sync`는 `pafi`를 `~/.local/bin`에 설치합니다. 프로젝트 디렉터리에서 `pafi`를 실행하면 됩니다. 다른 레시피는 `just --choose`로 고릅니다.

## 사용법

```sh
pafi [OPTIONS] [DIR]
```

`DIR`을 생략하면 현재 작업 디렉터리에서 찾습니다.

### 예시

`justfile`에서 `cargo test`를 실행하는 줄을 복사하려면 이렇게 합니다.

1. 프로젝트 디렉터리에서 `pafi`를 실행합니다.
2. **경로·파일 포함** (`Path includes`)에 `just`를 입력합니다.
3. `Tab`을 누르고 **문서 내용 포함** (`Content includes`)에 `cargo test`를 입력합니다.
4. 미리보기 창에서 찾은 줄을 확인합니다.
5. `Enter`를 누릅니다. `pafi`가 `justfile:25` 같은 참조를 복사하고 확인 배너를 띄웁니다.
6. 필요한 만큼 더 찾아 복사한 뒤 `Ctrl-C`나 `Ctrl-Q`로 종료합니다.

여러 참조를 고른 순서대로 복사하려면 결과 창에서 `Ctrl-T`나 `Space`로 표시한 뒤 `Enter`를 누릅니다.

### CLI 플래그

| 플래그 | 설명 |
| --- | --- |
| `--lang ko` 또는 `--lang en` | `LC_ALL`, `LC_MESSAGES`, `LANG`으로 정하는 UI 언어를 덮어씁니다. |
| `--rel` | 검색 루트 기준 상대 경로로 복사합니다. 기본값입니다. |
| `--abs` | 절대 경로로 복사합니다. |
| `--print` | 종료할 때 마지막으로 복사한 참조를 stdout에 출력합니다. |
| `--quiet` | 종료할 때 stderr에 찍는 복사 요약을 끕니다. |
| `-V`, `--version` | 패키지 버전을 출력합니다. |
| `-h`, `--help` | CLI 도움말을 출력합니다. |

## 키 바인딩

| 키 | 동작 |
| --- | --- |
| `Tab`, `Shift-Tab` | 보이는 입력칸과 결과 목록 사이로 포커스를 옮깁니다. |
| `Up`, `Down`, `Ctrl-P`, `Ctrl-N` | 어느 포커스에서든 선택한 결과를 위아래로 옮깁니다. |
| `j`, `k`, `/` | 결과 목록에 포커스가 있을 때 아래로, 위로 움직이거나 **경로·파일 포함**으로 이동합니다. |
| `Space`, `Ctrl-T` | 다중 선택 표시를 켜고 끕니다. `Space`는 결과 목록에서, `Ctrl-T`는 어디서든 됩니다. |
| `PageUp`, `PageDown` | 구문 강조된 미리보기 창을 스크롤합니다. |
| `Enter` | 내용 일치는 `path:line`, 파일 일치는 `path`를 클립보드로 복사합니다. |
| `Ctrl-F` | 파일 경로만 클립보드로 복사합니다. |
| `Ctrl-D` | 중복을 뺀 상위 디렉터리 경로를 클립보드로 복사합니다. |
| `Ctrl-J`, `e` | 선택한 파일을 일치한 줄에서 `$VISUAL` / `$EDITOR`로 열고, 에디터를 닫으면 `pafi`로 돌아옵니다. `e`는 결과 목록에서 됩니다. |
| `Ctrl-O` | 경로 제외, 내용 제외, 검색 폴더, 옵션이 있는 서랍을 열고 닫습니다. |
| `Ctrl-E` | 리터럴 스마트 케이스와 정규식 스마트 케이스를 오갑니다. |
| `Ctrl-R` | 상대 경로와 절대 경로 형식을 오갑니다. |
| `Ctrl-G` | `yazi`를 열어 새 검색 폴더를 고릅니다. |
| `Ctrl-V` | 숨김 파일 표시를 켜고 끕니다. |
| `Ctrl-X` | gitignore 대상 파일 표시를 켜고 끕니다. |
| `Ctrl-L` | 한국어와 영어 라벨을 오갑니다. |
| `F1`, `?` | 키 도움말을 켜고 끕니다. `?`는 결과 목록에 포커스가 있을 때 됩니다. |
| `Ctrl-C`, `Ctrl-Q` | `pafi`를 종료합니다. |

## 검색 규칙

- **리터럴 모드.** 기본으로 공백이 토큰을 나눕니다. 포함 입력칸은 모든 토큰이 맞아야 하고(`AND`), 제외 입력칸은 토큰 하나만 맞아도 걸러 냅니다(`OR`).
- **정규식 모드.** `Ctrl-E`를 누르면 입력 문자열 전체를 정규식 하나로 컴파일합니다.
- **스마트 케이스.** 토큰이나 정규식에 대문자가 없으면 대소문자를 구분하지 않습니다.
- **내용 제외.** **내용 제외**에 맞는 줄이 하나라도 있으면 파일 전체를 뺍니다. **문서 내용 포함**이 비어 있어도 마찬가지입니다.
- **건너뛰는 파일.** 내용 검색은 2 MiB가 넘는 파일, 앞 8 KiB에 NUL 바이트가 있는 파일, UTF-8이 아닌 파일을 건너뜁니다. 파일 하나에서 일치하는 줄은 최대 50개까지 담습니다.
- **클립보드 전송.** 복사할 때 OSC 52 시퀀스를 `/dev/tty`에 바로 쓰고 `xclip`이나 `xsel`은 부르지 않습니다. 그래서 OSC 52를 지원하는 터미널이면 SSH 너머에서도 복사됩니다.

## 개발

```sh
just check            # cargo fmt --check, cargo test, then cargo clippy with -D warnings
just run --lang en .  # run pafi from this checkout
just readme-diagrams  # regenerate assets/readme/how-it-works-*.svg
```

`just readme-diagrams`는 Archify 스킬로 `assets/readme/source/how-it-works.json`에서 다이어그램을 다시 만듭니다. 스킬이 `~/.claude/skills/archify`에 없으면 `ARCHIFY`에 스킬 디렉터리를 지정합니다.
