# REngine Editor

Markdown 기획서에서 Bevy 게임을 만들고, AI가 CLI와 로컬 MCP로 장면을 수정한 뒤 실제 입력과 카메라 프레임으로 확인하는 Rust 편집기입니다.

![프로젝트를 연 REngine Editor와 AutoPlay 테스트 버튼](docs/screens/autoplay-studio.png)

## 처음 실행하기

Windows용 압축 파일을 받은 경우 쓰기 가능한 폴더에 압축을 풀고 `rengine.exe`를 실행합니다. `examples/chimes.md`를 창에 놓으면 로그인 없이 첫 게임을 만들 수 있습니다.

소스에서 빌드할 때는 Rust와 Visual Studio C++ 빌드 도구가 필요합니다. 이 저장소에서 테스트한 조합은 Rust 1.100.1, Bevy 0.20.1, Windows x64입니다.

```powershell
$env:Path = "$HOME\.cargo\bin;$env:Path"
cargo build --release --locked
.\target\release\rengine.exe
```

1. 시작 창에 기획서 한 장을 놓습니다. 일반 Markdown은 F2에서 제작 담당으로 저장한 Codex CLI 또는 Claude Code CLI를 호출합니다. 예시로 [달빛 정원](examples/brief.md)을 사용할 수 있습니다. 기획서와 에셋 카탈로그 정보가 모델로 전달됩니다. 자동 검색에 실패하면 `RENGINE_CODEX` 또는 `RENGINE_CLAUDE`에 실행 파일 경로를 지정합니다.
2. 입력 파일 옆의 새 `.rengine` 폴더에 프로젝트가 만들어집니다. 같은 이름이 있으면 시작 창에서 다음 번호를 붙입니다. 프로젝트 폴더나 `game.json`을 놓으면 기존 프로젝트를 엽니다.
3. F5로 플레이하고 F6으로 씬과 속성을 봅니다. F7은 AutoPlay 1,000회, F8은 패키지 생성, F9는 기획서의 기본 입력 테스트, F10은 이번 AutoPlay 리포트 열기입니다. 완성된 Windows 게임은 프로젝트의 `dist/<빌드 폴더>/Game.exe`로 실행합니다. 다른 컴퓨터로 옮길 때는 해당 빌드 폴더 전체를 복사합니다.
4. `.rengine/plan.json`에서 AI의 가정과 `unmet`을 확인합니다. 리플레이 통과는 기록한 조건을 만족했다는 뜻입니다. 기획서 전체의 완성도와 시각 품질은 실제 프레임과 대조합니다.

[달빛 풍경](examples/chimes.md), [새벽의 신호탑](examples/signal.md), [새벽 배달](examples/courier.md)은 문서 안에 편집 명령이 있어 모델 없이 실행됩니다. 외부 전송을 원하지 않으면 `--offline`으로 실행합니다. 이 옵션은 명령 블록이 없을 때 중단합니다.

## AI Provider Manager

**F2**에서 제작·테스트·수정·재검증 담당을 각각 선택합니다. 설정 화면에 기획서를 놓거나 프로젝트를 열고 자율 실행을 시작합니다. 기본값은 수정 후보 저장입니다. 자동 적용을 켜면 동일 입력 재시험과 검증 담당 AI의 심사를 모두 통과한 변경을 적용하고 다음 라운드로 진행합니다. 완료 후 **F10**으로 실행 기록을 엽니다.

자율 실행은 내장 명령 블록이 있는 프로젝트에서도 게임 데이터와 검사 근거를 선택한 외부 AI에 보냅니다. 모델 사용료가 발생할 수 있습니다. F7 단독 검사는 로컬에서 실행합니다. [설정, 실행 및 검증 방법](docs/ai-provider-manager.md)을 참고하세요.

### AI Live Play

**F2 → Live Play → 자율 실행**을 선택하면 테스트 담당 AI가 현재 장면을 관찰하고 다음 조작을 결정합니다. 기본 **Hybrid**는 화면과 상태를 함께 사용합니다. **Vision**은 플레이 중 화면과 자신의 조작 기록을, **State**는 화면 없이 게임 상태를 사용합니다. 모델 응답을 기다리는 동안 게임 시간은 멈춥니다.

수정 담당이 문제를 진단해 후보를 만들면 엔진이 같은 입력을 재생하고 재검증 담당이 결과를 검토합니다. 이미지 모드에서는 외부 CLI에 게임 프레임도 전달됩니다. [모드별 설정과 실행 기록](docs/ai-live-play.md)에서 실행 한도, 자동 적용 조건, CLI 예시를 확인하세요.

![REngine Live Play](docs/screens/live-preview.png)

## REngine AutoPlay

[자동 플레이 테스트와 실패 재현](docs/autoplay.md)을 사용하면 정답 리플레이를 제외하고 공략 경로를 찾은 다음, 입력을 변형하고 문제 장면을 재현합니다. 후보 검증에는 같은 입력을 사용합니다. 검증 후에도 활성 프로젝트와 플레이어 저장 파일은 유지됩니다.

```powershell
python -B scripts/autoplay_examples.py
Start-Process .\Projects\AutoPlay\index.html
```

Python 없이도 에디터의 F7이나 `rengine autoplay <프로젝트>`로 개별 게임을 테스트할 수 있습니다.

## Warehouse 게임 모음

[일곱 데모의 사용법과 제작 과정](docs/warehouse-arcade.md)을 참고하세요. `Projects/Demos/Arcade.exe`에서 플레이 화면을 클릭해 게임을 시작합니다. 각 게임 폴더의 `game.json`을 에디터에 끌어다 놓으면 레벨과 테스트를 확인할 수 있습니다. 로컬 에셋을 포함한 생성물은 Git에 저장하지 않습니다.

## 명령줄에서 사용하기

```powershell
$re = ".\target\release\rengine.exe"
& $re create examples/signal.md Projects/Signal --offline
& $re review Projects/Signal --focus relay-1
& $re play Projects/Signal
& $re preview Projects/Signal --watch
```

미리보기의 출력 파일을 브라우저에서 열고 자동 새로고침을 켭니다. 위 명령은 감시가 끝날 때까지 실행됩니다. Ctrl+C로 종료합니다.

```powershell
& $re create examples/brief.md Projects/Garden
& $re revise examples/revise.md Projects/Garden --visual --dry-run
& $re call Projects/Garden get_project
& $re tools
```

`revise`는 변경 요청과 기존 게임 데이터, 플레이 이벤트를 수정 담당 CLI에 보냅니다. Codex CLI와 Claude Code CLI 모두 `--visual`로 플레이와 결과 PNG 두 장을 포함할 수 있습니다. `--dry-run`은 후보를 남기고 원본을 유지합니다. 두 명령 모두 모델 사용료가 발생할 수 있습니다.

## Unity 에셋 가져오기

시작 창에 `.unitypackage` 또는 ZIP을 놓습니다. 행을 선택하고 **Enter**를 누르면 한 항목을, **Ctrl+Enter**를 누르면 버튼에 표시된 범위를 최대 100개씩 가져옵니다. **Esc**로 목록을 닫습니다. 먼저 프로젝트 폴더를 열어 두면 그 프로젝트에 등록합니다. 열린 프로젝트가 없으면 원본 옆에 새 미리보기 프로젝트를 만듭니다.

Unity를 실행하지 않고 로컬에서 PNG, JPEG, 분할 스프라이트, WAV, Vorbis OGG, MP3, TTF, OTF, 정적 FBX, 자체 포함 GLB를 처리합니다. [Warehouse 검색, 선택 가져오기, 기획서 연결과 MCP 설정](docs/unity-import.md)을 참고하세요.

## 문서

- [제작 절차와 편집 예시](docs/editor-workflow.md) · [엔진 설계와 개발 단계](docs/ai-first-game-engine-design.md)
- [게임플레이와 이벤트](docs/gameplay.md) · [카메라·조작·HUD](docs/viewport.md) · [리그·IK·이펙트](docs/motion.md)
- [3D 쿼터뷰 생존 게임](docs/survival.md) · 예제 만들기, 시야와 기억, 조작·저장, 리플레이 관측과 1080p 성능 측정
- [지형·도로](docs/terrain.md) · [경로 탐색](docs/navigation.md) · [검토 페이지](docs/preview.md) · [백그라운드 작업](docs/jobs.md)

## 예제

| 기획서 | 검증하는 기능 |
| --- | --- |
| [달빛 정원](examples/brief.md) | 자연어 Markdown에서 새 게임 생성. 모델에 따라 결과가 달라집니다. |
| [달빛 풍경](examples/chimes.md) | 빈 씬에서 만든 소리·색 기억 퍼즐, 버튼, 타이머, 정답·오답과 재시작 |
| [새벽의 신호탑](examples/signal.md) | 1인칭 카메라, 신호 수집과 방벽, 움직이는 장애물과 한국어 HUD |
| [새벽 배달](examples/courier.md) | 3인칭 이동과 차량, NPC, 항구와 시장 간 구역 전환 |

![새벽의 신호탑 객체와 리그를 확인하는 검토 화면](docs/screens/review.png)

![새벽 배달의 주행 화면](docs/screens/delivery.png)

![달빛 풍경의 음과 순서를 기억하는 장면](docs/screens/chimes.png)

## 개발과 검사

```powershell
cargo test --locked
cargo test --locked --no-default-features
cargo run --locked -- benchmark
./scripts/verify-editor.ps1
./scripts/profile-world.ps1
./scripts/package-editor.ps1
```

PowerShell 7에서 `verify-editor.ps1`은 릴리스 실행 파일로 세 게임과 GPU 프레임, 검토 화면, 저장 복구를 검사합니다. `profile-world.ps1`은 같은 주행 경로에서 구역 수에 따른 [프레임 시간과 메모리](docs/phases/phase-5.md)를 측정합니다. 두 검사 모두 압축을 푼 폴더에서도 실행할 수 있습니다. 소스 저장소의 `package-editor.ps1`은 현재 릴리스 실행 파일과 예제, 문서를 `target/portable` 하위의 새 폴더에 담고 ZIP을 만듭니다.

렌더러가 없는 CI에서는 `--no-default-features`로 편집과 시뮬레이션을 검사합니다. 이 구성에서 `create`를 사용할 때는 `--no-package`를 지정합니다. 기존 Demo1은 별도 Cargo 프로젝트입니다. 공용 편집기 빌드에는 `Projects/`가 필요하지 않습니다.
