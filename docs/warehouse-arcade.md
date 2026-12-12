# REngine Arcade · Warehouse 게임 모음

## 플레이

`Projects/Demos/Arcade.exe`를 열고 원하는 화면을 클릭합니다. 숫자 1~7 또는 방향키로 고른 뒤 Enter를 눌러도 됩니다. 각 게임의 제목 화면에서 Enter로 시작합니다. R은 재시작, Esc는 게임 종료입니다. 게임 중 F5로 저장하고 F9로 불러올 수 있습니다. 창이 닫히면 다른 게임을 선택할 수 있습니다.

| 번호 | 프로젝트 | 목표와 조작 |
|---|---|---|
| 1 | fps · 헬리오스 중계소 | 마우스 오른쪽 버튼을 누르고 드래그해 조준하고 왼쪽 클릭 또는 J로 펄스를 발사합니다. WASD로 이동하며 세 편대의 드론 9기를 차단합니다. 방향키 좌우와 Page Up, Page Down으로도 시점을 조절합니다. |
| 2 | rogue · 등불 아래 세 계단 | WASD로 한 칸씩 이동하고 적에게 부딪혀 공격합니다. E로 대기하고 Space로 파동을 씁니다. 보물 상자에서 능력을 고르고 층마다 열쇠를 찾아 세 층을 내려갑니다. 재도전 시 맵 배치가 바뀝니다. |
| 3 | strategy · 풍등 군도 | 다음 파도가 올 섬을 확인하고 자원 생산과 등대 건설에 명령을 배분합니다. 섬을 누르면 방파제를 보수합니다. 세 섬을 여덟 밤 동안 유지하고 등대 세 곳에 불을 켭니다. |
| 4 | souls · 저무는 섬의 서약 | A와 D로 이동하고 J로 공격합니다. 수호자의 공격 예고에 맞춰 Space로 회피 후 반격합니다. 체력이 줄면 E로 회복합니다. |
| 5 | platform · 별이 잠든 숲 | A와 D로 달리고 Space로 점프합니다. 긴 골짜기는 공중에서 Shift로 돌진해 건넙니다. 별 8개를 모두 모아 숲의 문을 열어야 합니다. |
| 6 | racing · 선셋 그랑프리 | W 가속, S 감속, A와 D 조향, Shift 부스트를 사용합니다. 다섯 번째 충돌을 피하고 상대보다 먼저 두 바퀴를 완주합니다. |
| 7 | puzzle · 별의 회로 | 타일을 눌러 시계 방향으로 회전합니다. 보석과 십자 회로는 고정됩니다. 회전 횟수 안에 16칸을 모두 연결하고 E로 다음 별자리로 넘어갑니다. 네 번째 회로가 완성되면 승리합니다. |

Arcade는 프로젝트의 현재 게임 데이터를 엽니다. 빌드할 때의 버전만 독립 실행하려면 각 프로젝트의 `dist/<빌드 폴더>/Game.exe`를 엽니다. 해당 폴더 안의 리소스와 `game.json`, `release.id`가 필요합니다. `games.json`에 실행 파일 상대 경로와 검증한 리비전이 있습니다. 데모 선택 화면에는 빌드 당시의 플레이 프레임이 표시됩니다.

## 로컬에서 다시 만들기

Windows에서 렌더 기능이 포함된 Rust 릴리스 빌드와 Python 3.12 표준 라이브러리를 사용합니다. 실행에는 Python과 원본 Warehouse가 필요하지 않습니다. 새 경로를 지정하면 기존 프로젝트와 세이브가 보존됩니다.

```powershell
cargo build --release --locked
python -B scripts/demos/build.py --warehouse D:\Works\Unity\Warehouse --out Projects/Demos-next
.\Projects\Demos-next\Arcade.exe
```

* 개별 제작은 `python -B scripts/demos/build.py fps racing`처럼 이름을 지정합니다. 출력 경로를 생략하면 시간별로 새 폴더를 만듭니다. `--quick`은 패키징과 GPU 캡처를 건너뜁니다.
* 생성 스크립트는 Warehouse 원본에 쓰지 않습니다. Unity의 FBX 및 머티리얼은 REngine의 `unity import --stage`를 거쳐 GLB로 변환합니다. 직접 제공된 ZIP 안에서는 지정된 개별 미디어 파일만 읽습니다. 실행 코드나 Unity의 C# 스크립트를 가져오지 않습니다.
* `docs/warehouse.json`은 선택한 팩과 경로, 자른 영역과 반전 여부를 기록합니다. 실제로 선택된 항목은 `game.json`의 에셋 태그에도 있습니다. 원본 명칭을 바꿨다면 해당 장르의 생성 스크립트에서 경로를 수정하세요. 각 패키지의 배포 조건은 별도로 확인해야 합니다.
* `rengine unity slice atlas.png frames frames.json`은 좌측 상단 기준으로 프레임을 내보냅니다. 예를 들어 `[{"id":"idle-left","crop":[0,0,32,48],"flip":true}]`는 첫 프레임을 자른 뒤 좌우 반전합니다. 기존 출력 파일은 덮어쓰지 않습니다.
* 원본과 변환본은 로컬에서 관리합니다. 소스 위치와 크기, 수정 시각, 변환 옵션을 기준으로 `target/demo-cache`에 변환본을 재사용합니다.

## 에디터와 자동 검증

각 데모의 `docs/game-design.md`에 한국어 목표와 편집 명령, 승리 리플레이, 추가 시나리오가 있습니다. 생성 시 `create --offline`으로 기획서를 컴파일합니다. 60Hz 시뮬레이션은 헤드리스 테스트, 뷰포트, 배포 게임에서 공통으로 사용합니다. 장르별 규칙은 `crates/rengine-editor/src/sim/<이름>.rs`, 레벨과 UI 및 입력 기록은 `scripts/demos/<이름>.py`에 있습니다.

`mechanic`은 해당 장르의 규칙을 고릅니다. 장르별 코드는 ID로 레벨 오브젝트와 상호작용하므로 ID를 바꿀 때는 규칙의 참조도 맞춰야 합니다. 기본 템플릿에서 이 속성을 생략하면 기존 이동·충돌·이벤트 처리가 적용됩니다. `vars`의 정수는 HUD의 `{변수명}`에 표시됩니다. `fire`는 왼쪽 클릭 또는 J, `dash`는 Shift 또는 K에 대응합니다. 2D 플레이어의 `fixed_camera` 태그는 화면을 원점에 고정합니다.

```powershell
$re = ".\target\release\rengine.exe"
& $re play Projects/Demos-next/fps
& $re review Projects/Demos-next/strategy
& $re verify Projects/Demos-next/puzzle --no-capture
& $re capture Projects/Demos-next/racing 308
$env:RENGINE_DEMOS = (Resolve-Path Projects/Demos-next).Path
cargo test --locked --test demos -- --ignored --nocapture
```

일곱 프로젝트를 모두 빌드한 뒤 위 통합 테스트를 실행하면 승리 경로 중간에서 저장하고 새 월드로 복원합니다. 남은 동일 입력을 적용한 뒤 두 월드의 최종 상태와 재시작 시 초기화를 확인합니다. 각 오디오 파일도 Bevy 디코더로 읽어 무음이 아닌 샘플을 확인합니다. 배포 빌드는 각 `Game.exe --verify`가 보고한 승리 시점과 이벤트 순서를 에디터의 결과와 대조합니다.
