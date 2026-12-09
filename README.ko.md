<div align="center">

<img src="docs/brand/256x256.png" alt="Lore" width="112" height="112" />

# Lore — 코딩 에이전트를 위한 프로젝트 기억

**코드가 알려 주지 못하는 것을 AI에게 남기세요.**

도구가 실제로 어떻게 동작하는지, 어떻게 일하길 원하는지, 프로젝트가 따르는 규칙을 Claude Code와 Codex를 위해 남기는 데스크톱 앱입니다.<br />
남길 것을 직접 승인하고, 근거를 확인하고, 같은 Markdown 기억을 여러 도구와 PC에서 이어 씁니다.

[다운로드](https://github.com/JunYoungJo/lore/releases) · [시작하기](#시작하기) · [여러 PC에서 공유](#여러-pc에서-공유) · [문서](#문서) · [English](README.md)

![Status](https://img.shields.io/badge/status-in%20development-c0851a)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-18-61DAFB?logo=react&logoColor=black)
![TypeScript](https://img.shields.io/badge/TypeScript-3178C6?logo=typescript&logoColor=white)

<img src="docs/screenshots/main.png" alt="현재 기록·처리할 일·최근 기억·동기화 상태가 보이는 영어 메인 화면, 다크 테마" width="400" />
<img src="docs/screenshots/main-light.png" alt="같은 영어 메인 화면의 라이트 테마" width="400" />

<sub>실제 메인 트레이 화면의 다크·라이트 테마입니다. 시험용 데이터를 사용했으며 앱 UI는 영어입니다.</sub>

</div>

## 왜 Lore인가요?

새 세션의 에이전트는 코드를 읽을 수 있지만, 코드에 적혀 있지 않은 것은 알 수 없습니다. 빌드 서버에서는 인터넷이 안 된다는 것, 파일을 지우기 전에 물어봐 주길 원한다는 것, 모든 변경이 Windows와 macOS에서 함께 동작해야 한다는 것 같은 것들입니다. 이런 것은 세션마다 다시 알아내거나, 모르고 틀립니다.

Lore는 여러 코딩 도구와 PC를 오가며 프로젝트를 오래 이어 가는 개발자를 위한 앱입니다. 이런 내용을 **주제별 문서**로 남기고, 근거가 된 발언과 Git 이력을 함께 보관합니다.

- **무엇을 남길지는 사용자가 정합니다** — 작업 중인 세션이 알게 된 그 자리에서 기록 후보를 표시합니다. 도구·시스템·도메인이 실제로 어떻게 동작하는지(fact), 사용자가 에이전트에게 원하는 작업 방식(practice), 프로젝트의 모든 작업이 따라야 할 규칙(rule)이며, 각각 사용자의 말인지 에이전트의 발견·제안인지가 함께 표시됩니다. 기능 하나에만 필요한 것, 제품 설명, 작업 진행 상황은 남기지 않습니다. Lore는 후보를 근거가 된 사용자 발언과 함께 목록으로 보여 주고, 승인한 것만 노트에 반영합니다.
- **기억을 직접 확인할 수 있습니다** — 노트에는 그 노트를 만든 인용문이 누가 언제 한 말인지와 함께 적힙니다. 기존 노트를 바꾸거나 끝내는 후보는 승인 전에 그 노트의 해당 대목을 그대로 보여 줍니다.
- **도구와 PC가 바뀌어도 이어 씁니다** — Claude Code와 Codex가 qmd MCP로 같은 기억을 찾습니다. Git으로 문서와 근거를 함께 옮깁니다. 양쪽 PC의 변경은 묻지 않고 병합하고, 살펴볼 노트는 그 뒤에 목록으로 보여 줍니다.

## 주요 기능

- **작업하면서 표시** — 에이전트 지침의 Lore 절이 Claude Code·Codex 세션에 무엇을 남기는지 알려 주므로, 세션은 그것을 알게 된 자리에서 표시합니다. 표시가 바꾸거나 끝내는 노트를 지정하는 방법과 나중에 표시를 바꾸거나 취소하는 방법은 mark 명령의 도움말이 알려 줍니다. 프롬프트 훅은 메시지마다 기억이 켜져 있다는 것만 알립니다. 세션 종료와 압축 직전 훅은 세션을 큐에 넣고, 트레이 앱이 이전에 처리한 뒤에 남긴 표시만 읽습니다. 나중에 대화에서 후보를 찾지는 않습니다.
- **diff가 아닌 후보 목록** — Candidates 창은 세션별로 한 줄에 한 문장씩 보여 줍니다. 하나씩 보면서 필요하면 문장을 다듬고, 승인·버림·나중에 중 하나로 정한 뒤 한 번에 적용합니다.
- **주제별 기억** — 기록 모델이 승인된 후보를 프로젝트·공통 노트에 반영합니다. 새 노트를 쓰거나 기존 노트에 내용을 더하고, 사용자에게 보여 준 노트만 고치거나 지웁니다. 승인한 내용이 보여 주지 않은 노트와 어긋나거나 그 노트를 끝내면, 그 노트는 그대로 두고 그 변경을 새 후보로 다시 올립니다. 승인된 후보에 근거하지 않은 변경은 프로그램이 거부합니다.
- **기다리거나 자동 승인** — 보지 않은 후보는 계속 기다립니다. 원하면 정한 일수가 지난 뒤 그대로 승인하게 할 수 있습니다.
- **확인할 수 있는 근거** — 노트마다 그 노트를 만든 인용문을 적습니다. 근거가 노트 안에 있으므로 다른 PC로 함께 옮겨집니다.
- **Markdown과 검색** — 선택한 폴더에 문서를 보관하고 [qmd](https://github.com/tobi/qmd)로 색인합니다. 후속 에이전트는 qmd MCP로 관련 기억을 검색할 수 있습니다. 후보는 그 세션이 있었던 PC의 앱 데이터베이스에만 둡니다.
- **직접 정하지 않은 변경의 검토** — 자동 승인이나 정리로 바뀐 노트는 이전 내용과 나란히 비교해 볼 수 있습니다.
- **기다리지 않는 Git 공유** — 동기화는 묻지 않고 커밋·병합·push합니다. 두 PC가 같은 줄을 고쳤으면 양쪽 줄을 모두 남기고 그 노트를 확인할 항목에 올립니다. 두 PC가 모두 고친 노트는 Git 줄 충돌이 없어도 기록 모델로 비교하며, 서로 맞지 않는 내용은 인용한 근거, 선택할 문구, 적용 전후의 노트와 함께 목록에 올립니다.
- **중단 후 복구** — 대기·실패한 세션을 확인하고 다시 시도하거나, 실패한 세션에 그때까지 있던 내용을 넘길 수 있습니다. 승인했지만 반영하지 못한 묶음은 다시 시도하거나 목록으로 되돌릴 수 있습니다. 실패한 동기화는 다른 작업을 멈추지 않고 백그라운드에서 다시 시도합니다.
- **트레이에서 작업 확인** — 지금 읽거나 쓰는 작업, 대기 세션, 최근 기억을 확인합니다. **Needs attention**에 연결 문제·검토할 후보·검토할 노트·실패·공유하지 못한 기억을 모으고, 하단에서 동기화 상태를 확인하거나 동기화합니다. 최근 활동에서 바뀐 노트 목록을 열 수 있습니다.
- **바꾸면 적용되는 설정** — CLI가 제공하는 목록에서 기록 모델과 지원하는 effort를 고릅니다. 목록을 읽지 못하면 모델 이름을 직접 입력합니다. 시스템·라이트·다크 테마와 처리 한도를 설정할 수 있습니다.
- **연동 관리** — **Manage Lore**에서 AI 연결, 기억 폴더, 이 PC의 검색 색인과 도구를 따로 관리합니다. 파일·훅 상태를 확인해 연결을 복구·해제하고, 임베딩 모델을 바꾸기 전에 색인 재생성을 확인합니다.
- **첫 실행 안내** — 필요한 준비를 확인하고 내장 터미널에서 설치·로그인 명령을 실행해 AI 도구를 연결합니다. 연결 준비와 실제 기록·검색 확인을 구분하며, 이후 관리는 별도 창에서 진행합니다.
- **서명된 앱 업데이트** — 시작 시, 트레이 메뉴, **Settings → App updates**에서 새 버전을 확인합니다. 릴리즈 노트를 읽고 **Install & restart**를 선택합니다. 기록·동기화·검토·설정 작업을 마쳐야 설치할 수 있습니다.

<p align="center">
  <img src="docs/screenshots/onboarding.png" alt="프로젝트의 규칙을 기억하는 예시를 보여 주는 Lore 첫 실행 안내" width="720" />
</p>

첫 실행 안내 화면입니다. 이후의 복구와 해제는 별도의 연동 관리 창에서 합니다.

<details>
<summary>설정·세션 큐·바뀐 노트 목록</summary>

<img src="docs/screenshots/settings.png" alt="기록 모델·effort, 기억 동기화와 연결 설정" width="400" />
<img src="docs/screenshots/queue.png" alt="기록 중·대기 중인 세션을 보여 주는 영어 큐 화면" width="400" />
<img src="docs/screenshots/notes.png" alt="최근 활동에서 해당 기록이 바꾼 노트를 카드로 열어 보는 화면" width="400" />

</details>

<details>
<summary>연결과 로컬 검색 관리</summary>

<img src="docs/screenshots/integrations.png" alt="Codex 연결의 파일별·훅별 상태를 보여 주는 Manage Lore 화면" width="900" />
<img src="docs/screenshots/search-index.png" alt="이 PC의 임베딩 모델·컬렉션·색인 경로를 보여 주는 검색 관리 화면" width="900" />

</details>

## 동작 흐름

```text
세션이 진행되는 동안 fact·practice·rule을 표시: 누구의 것인지와 근거가 된 사용자 발언
Claude Code / Codex의 세션 종료 또는 압축 직전
  → 훅이 원문 경로를 로컬 큐에 등록
  → Lore가 표시를 읽어 바꾸기·취소를 적용하고, 인용한 발언을 사용자 말에서 찾음
    (표시가 노트를 직접 지정했으면 Lore가 그 노트와 대목을 확인)
  → 사용자가 Candidates 창에서 후보를 승인·수정·삭제
  → 모델이 승인된 후보를 노트에 반영, Lore가 변경마다 근거가 된 후보를 검사한 뒤
    저장·커밋하고 qmd 색인 갱신
  → 승인한 후보가 지정하지 않은 노트를 바꿔야 하면 그 변경을 새 후보로 올림
  → 다음 세션에서 qmd MCP로 관련 기억 조회
```

세션이 제안하고 사용자가 정합니다. 세션이 표시하지 않은 것은 후보가 되지 않습니다. 프로그램의 검사는 사용자가 하지 않은 말을 사용자 말로 보여 주지 않게 하고, 승인되지 않은 내용에 근거한 변경과 유효하지 않은 수정을 걸러내지만, 기억의 정확성을 증명하지는 않습니다. 후속 에이전트에도 qmd MCP와 기억을 찾아보라는 지침이 필요합니다. 노트가 있다고 모든 세션이 기억을 자동 활용하는 것은 아닙니다.

## 시작하기

초기 개발 단계의 프로젝트입니다. [GitHub Releases](https://github.com/JunYoungJo/lore/releases)에서 설치 파일을 제공하며, 아래 방법으로 소스에서 빌드할 수도 있습니다.

### 설치

- **macOS:** Apple Silicon(`aarch64`) 또는 Intel(`x64`)용 DMG를 선택하고 Lore를 Applications로 옮긴 뒤 실행합니다.
- **Windows:** `x64-setup.exe` NSIS 설치본을 사용합니다.
- **Linux:** 앱 내 업데이트에는 AppImage를 사용합니다. DEB는 새 패키지를 설치해 갱신합니다.

macOS 빌드에는 ad-hoc 서명을 적용하며, Apple Developer ID와 공증은 적용하지 않습니다. macOS가 실행을 차단할 수 있으며, 실행을 시도한 뒤 **시스템 설정 → 개인정보 보호 및 보안 → 그래도 열기**가 표시되면 직접 허용할 수 있습니다. Windows 코드 서명 인증서는 적용하지 않습니다. Tauri 업데이트 서명과 운영체제 코드 서명은 별개입니다. 설치 후 첫 실행 안내에서 코딩 도구와 기억 폴더를 준비합니다.

### 필요한 것

- 로그인된 Codex 또는 Claude CLI: 기록 모델 실행에 사용합니다.
- 이 PC에서 실행 가능한 [qmd](https://github.com/tobi/qmd): 색인과 검색에 사용합니다.
- 동기화에는 Git 2.38 이상과 기억 저장소의 remote·현재 브랜치 upstream이 필요합니다.
- 소스 빌드에는 stable Rust, Node.js 24, pnpm과 운영체제별 [Tauri 2 사전 준비](https://v2.tauri.app/start/prerequisites/)가 필요합니다.

모델 호출은 실행되는 CLI의 인증과 사용 한도를 사용하며 제공자의 과금이 발생할 수 있습니다. 실행되는 CLI는 **Settings → Recording**의 첫째 CLI이고, 둘째 CLI를 켜 두었는데 첫째가 실행되지 못하면 둘째입니다. 처리에 필요한 승인된 후보와 노트는 해당 모델 제공자에게 전달됩니다.

### 빌드와 실행

이 저장소를 체크아웃한 폴더에서 실행합니다.

```sh
pnpm install --frozen-lockfile
pnpm tauri dev                  # 개발용 실행, 화면 변경 시 새로고침
pnpm tauri build                # 현재 운영체제의 앱 패키지 빌드
```

앱 실행 파일은 `lore`(Windows는 `lore.exe`), 훅 CLI는 `lore-cli`(Windows는 `lore-cli.exe`), 앱 식별자는 `io.github.junyoungjo.lore`입니다. CLI는 빌드·패키징에 함께 포함됩니다. 셸 PATH에 자동 등록되지는 않으므로 필요하면 전체 경로로 실행합니다. macOS 번들에서는 `Lore.app/Contents/MacOS/lore-cli`, Windows에서는 앱과 같은 폴더의 `lore-cli.exe`입니다.

### 기억 저장소 연결

1. 처음 실행하면 설정 안내가 열립니다. 기존 설치에서는 **Settings → Advanced → Run setup guide again**으로 엽니다.
2. 기억이 쓰이는 예시를 살펴보고 사용할 AI 도구를 선택합니다. 앱이 이 PC의 도구·로그인을 확인하며, 부족한 설치·로그인 작업에만 터미널을 엽니다.
3. 기존 기억 폴더를 선택하거나, 빈 폴더에 새 Git 저장소를 만들거나, 기억 remote를 clone합니다. 기본 위치는 `~/Documents/lore-memory`입니다.
4. **What will change?**에서 변경 범위를 확인하고 **Connect & prepare memory**를 누릅니다. 로컬 색인과 qmd MCP·짧은 메모리 지침·메모리 스킬·세션 훅을 준비하며 기존 사용자 지침은 보존합니다.
5. AI 도구를 다시 시작하고, Codex의 `/hooks`에서 Lore 훅을 신뢰로 표시합니다. `/mcp`에서 `qmd` 연결을 확인합니다. 앱이 신뢰 승인을 대신하지는 않습니다.
6. 새 색인은 한국어를 지원하는 Qwen3-Embedding-0.6B를 쓰고 기존 모델은 유지합니다. **Manage Lore → Search index**에서 embeddinggemma-300M으로 바꾸거나 되돌릴 수 있고, 바꾸면 그 PC의 색인을 다시 만듭니다. 준비가 끝나면 바로 사용을 시작할 수 있습니다.
7. 일반 Git 프로젝트 세션에서 AI에게 프로젝트의 규칙을 하나 알려 주고 세션을 끝낸 뒤, Lore가 보여 주는 후보를 승인하고 새 세션에서 찾아보십시오. 외부 세션의 실험은 설정 완료를 막지 않습니다. 앱은 연결 준비와 실제 기록·검색 확인을 구분합니다.

**Set up later**로 진행 위치를 저장하고 나중에 이어갈 수 있습니다. **Settings → Connections → Manage connections**로 별도의 **Manage Lore** 창을 엽니다. 클라이언트별 MCP·지침·메모리 스킬·훅 상태를 확인하고, 기억 폴더·색인·필요한 도구는 각각의 페이지에서 관리합니다. 보존 범위·플랫폼별 설치 제한은 [설정 안내](docs/setup.md)에 있습니다. 수동으로 확인하려면 `lore-cli doctor`, 앱을 종료한 상태에서 색인하려면 `lore-cli index`를 사용합니다.

**Settings → Recording**의 모델·effort 선택지는 로그인한 CLI가 제공하는 목록을 따릅니다. 목록을 읽지 못하면 모델 이름을 직접 입력할 수 있습니다. 설정은 바꾸면 적용되고, 글자 칸은 포커스를 옮기거나 Enter를 누르면 저장합니다. **General → Appearance**에서 System·Light·Dark를 고릅니다. 기록 모델은 기억을 작성하고, qmd는 색인과 검색을 맡습니다. 검색용 임베딩 모델은 **Manage Lore → Search index**에서 별도로 관리합니다.

앱이 꺼져 있어도 훅은 큐에 등록하며, 앱을 다시 켜면 처리합니다. 훅이 실행되지 않은 세션은 자동으로 찾지 않습니다. 필요하면 `lore-cli scan`으로 직접 큐에 넣습니다.

같은 기억을 다른 PC에서 쓰려면 [다른 PC에서 기억 쓰기](docs/multiplatform.md#using-the-memory-on-another-pc)를 따릅니다.

## 여러 PC에서 공유

각 PC에 같은 **기억 Git 저장소**를 clone하고 앱에 그 PC의 경로를 지정합니다. 소스 프로젝트의 체크아웃 이름이 다르면 [고정 프로젝트 ID](docs/multiplatform.md#stable-project-id)를 사용합니다.

**Settings → Memory & sync → Auto-sync**를 켭니다. 그 뒤로는 동기화에 사용자 작업이 필요하지 않습니다.

1. 승인된 후보를 반영하면 앱이 바뀐 노트를 커밋합니다.
2. 다른 PC의 커밋을 가져와 병합합니다. 서로 다른 노트를 고쳤거나 같은 노트의 다른 위치를 고친 경우는 그대로 합칩니다.
3. 두 PC가 같은 줄을 고친 경우에는 양쪽 줄을 모두 남기고, 그 노트를 **확인할 항목**에 올립니다.
4. 이 PC의 검색 색인을 갱신하고 push합니다. 강제 push는 하지 않으며, 다른 PC가 먼저 push했으면 다시 병합해 보냅니다.

공유되는 것은 노트뿐입니다. 후보는 그 세션이 있었던 PC에 남고, 그 PC에서 승인합니다. 동기화 때문에 세션 읽기와 노트 반영이 멈추지 않습니다. 실패한 동기화는 다음 주기에 다시 시도하고, 연속 3번 실패했을 때만 알립니다. **Auto-sync는 기본 꺼짐입니다.** 꺼져 있어도 노트를 반영할 때마다 커밋은 하며, **Sync now**를 누를 때 공유합니다.

동기화가 끝나면 두 PC가 모두 고친 노트만 기록 모델로 비교합니다. 서로 맞지 않는 내용을 찾으면 인용한 근거, 선택할 문구와 함께 같은 목록에 올립니다. 이때 노트는 이미 병합·공유된 상태이므로 목록은 원할 때 보면 되고, 보지 않아도 됩니다.

<img src="docs/screenshots/sync-review.png" alt="확인할 항목 목록, 인용한 근거, 선택할 문구, 적용 후 미리보기가 있는 동기화 창" width="900" />

<details>
<summary>양쪽 줄을 모두 남긴 노트 화면</summary>

<img src="docs/screenshots/sync-merged.png" alt="두 PC가 모두 고친 노트의 동기화 전 문서와 병합된 문서를 나란히 보여 주는 화면" width="900" />

</details>

노트 검토는 동기화와 별개이고 선택 사항입니다. **Needs attention**의 **Review**는 마지막 검토 뒤 이 PC에서 자동 승인이나 정리로 바뀐 노트를 보여 줍니다. 실패와 재시도, CLI는 [동기화 안내](docs/sync-review.md)에 설명했습니다. 모델이 모순을 놓칠 수 있으므로 근거와 제안 문구를 확인해야 합니다.

## 데이터와 공유 범위

```text
lore-memory/
├── common/                  # 공통 기억
└── projects/<project-id>/   # 프로젝트별 기억
```

큐·후보·설정·모델 실행 자료·qmd 색인은 PC별 앱 데이터에 두며 기억 폴더와 분리하고 동기화하지 않습니다. 노트는 그 노트를 만든 인용문을 `Sources` 절에 직접 적으며, 대화 사본은 기억 폴더에 만들지 않습니다.

Git으로는 **기억 저장소에 커밋한 모든 파일**이 공유됩니다. 노트에는 인용한 문장이 누가 언제 한 말인지와 함께 들어 있으므로 저장소의 공개 범위와 내용을 확인해야 합니다. 모델 처리에 필요한 승인된 후보와 노트는 선택한 CLI의 제공자에게 전달됩니다. 전체 기능이 오프라인으로 동작하는 앱은 아닙니다.

## 플랫폼별 확인 상태

| 운영체제 | 빌드 구성 | 이 브랜치에서 확인한 범위 |
| --- | --- | --- |
| macOS | app / dmg | 릴리즈 CI에서 두 아키텍처의 앱·CLI ad-hoc 서명 검사. Developer ID·공증 미적용 |
| Windows | NSIS 설치본 | 릴리즈 CI에서 테스트 실행·설치본 빌드. 코드 서명 인증서 미적용 |
| Linux | deb / AppImage | 플랫폼 코드와 CI 구성. 실제 데스크톱 실행 미확인 |

빌드와 자동 검사만으로 모든 운영체제의 훅·알림·데스크톱 연동을 확인한 것은 아닙니다. 최신 UI 캡처는 프런트엔드 예제 응답으로 렌더링했습니다. 운영체제별 실제 설치·업그레이드 흐름은 별도로 확인해야 합니다.

## 개발과 검증

```sh
pnpm build:cli                     # 새 체크아웃에서 Rust 검사 전에 필요
cargo test --workspace --locked
pnpm test
pnpm typecheck
```

자동 테스트는 고정 입력과 임시 저장소를 사용하며 실제 모델·qmd를 호출하지 않습니다. 별도 평가를 실행하면 실제 모델을 호출하고 사용량이 발생합니다.

```sh
node scripts/evaluate-memory.mjs --backend codex
node scripts/evaluate-cleanup.mjs --backend codex
node scripts/evaluate-sync.mjs --backend codex
```

세 평가는 qmd를 색인 대체 구현으로 바꿔 실행합니다. 모델 출력과 프로그램 동작을 확인하는 평가이며 실제 검색 품질이나 장기 효용의 검증은 아닙니다.

| 경로 | 역할 |
| --- | --- |
| `crates/core/` | 원문 해석, 기록, 검사, 큐, qmd 연동, Git 동기화 |
| `crates/cli/` | 훅 접수, 진단, 수동 처리와 복구 |
| `src-tauri/` | 앱 실행, 트레이, 창, 알림, 백그라운드 처리 |
| `src/` | React·TypeScript 화면 |
| `scripts/` | 빌드 도구와 실제 모델 평가 |

## 문서

- [상세 사용법과 CLI](docs/usage.md) — 영어
- [여러 PC 설정·경로](docs/multiplatform.md) — 영어
- [동기화와 확인할 항목](docs/sync-review.md) — 영어
- [데스크톱 릴리즈와 앱 업데이트](docs/releasing.md) — 영어

## 라이선스

[MIT](LICENSE)
