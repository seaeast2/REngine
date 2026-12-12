# REngine Editor 제작 절차

[시작하기](../README.md) · [설계](ai-first-game-engine-design.md)

## 사용자가 주는 것과 만드는 것

최소 입력은 UTF-8 Markdown 한 파일이다. 어떤 행동을 반복하는지, 무엇을 달성해야 하는지, 실패와 재시도 규칙은 무엇인지 기획서에 쓰면 생성 결과를 판정하기 쉽다. [AI Provider Manager](ai-provider-manager.md)에서 역할별로 Codex CLI와 Claude Code CLI를 선택한다. 편집기는 Markdown을 표준 입력으로 전달하고 답변의 JSON만 편집 명령으로 파싱한다. 모델이 작성한 셸 명령이나 Rust 소스를 실행하는 단계는 없다.

거의 같은 기획으로 여러 안을 비교할 때는 생성된 `.rengine/plan.json`의 `plan` 객체를 Markdown의 `rengine` 코드 블록 하나에 넣는다. 해당 블록이 있으면 산문을 다시 해석하지 않는다. 이미지를 포함한 리소스는 프로젝트의 `assets/`에 두고 기획 명령에서 경로와 라이선스를 지정한다. 자동 다운로드, 외부 이미지·음악 생성과 사용권 확보는 제공하지 않는다.

| 결과 위치 | 의미 |
| --- | --- |
| `docs/game-design.md` | 최초 기획서 사본. 내용이 다른 원본은 덮어쓰지 않는다. |
| `game.json` | 리비전 번호, 이전 해시, 기획 문서 목록 해시와 실행 가능한 게임 데이터 |
| `.rengine/planning/` | 자유 서술에서 나온 각 시도와 오류. 최대 세 번 시도한다. |
| `.rengine/plan.json` | 처음 채택한 명령, 기획 해시, 모델 호출 횟수와 남은 요구사항 |
| `.rengine/revisions/` | `revise`의 변경 요청과 검증된 후보 기록 |
| `.rengine/autopilot/` | 자율 실행 진행 현황과 AI 판단, [Live Play](ai-live-play.md) 입력 리플레이와 장면, 동일 조건 재검증 기록 |
| `.rengine/candidates/`, `.rengine/history/` | 아직 적용하지 않은 파일과 복구할 이전 파일 |
| `.rengine/preview.html` | 기획 문서, 씬 지도, 카탈로그, 검색과 속성 검토 |
| `.rengine/evidence/`, `.rengine/frames/` | 리비전과 틱으로 연결된 관측, 회귀 조건, 플레이 이벤트와 PNG |
| `.rengine/jobs/` | 오래 걸리는 작업의 상태와 결과 |
| `dist/<빌드 폴더>/` | 현재 플랫폼의 실행 파일, 실행용 게임 데이터, 등록한 에셋, 검증 결과 |

`create`는 최초 프로젝트 생성 후 기본으로 타이틀, 첫 승리 전 중간 시점, 마지막 틱을 렌더링한다. `--no-capture`를 쓰면 GPU 단계를 생략한다. `--no-package`는 패키지를 만들지 않는다. GPU 프레임을 얻지 못하면 `capture_status`에 실패를 기록한다. 생성된 프로젝트는 남아 있으므로 `verify`, `build`만 다시 실행할 수 있다. 원본 기획서와 게임은 Git에 보관하고, 에셋을 교체할 때는 이전 버전도 보관한다. 리비전 복구 대상은 게임 데이터이며 외부 에셋 파일을 복원하지 않는다.

## 상용 편집기에서 가져온 작업 방식

| 비교한 기능 | 공용 편집기에서 수행하는 작업 | 한계 |
| --- | --- | --- |
| [Unity Hierarchy](https://docs.unity3d.com/cn/6000.0/Manual/hierarchy-reference.html), [Unreal Level Viewport와 Details](https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-engine-interface-and-navigation) | ID 검색과 속성 조회, 선택 외곽선, 초점 이동, 게임 카메라 재생 | 사람용 검토 창은 읽기 전용이다. 변환은 명령으로 적용한다. |
| [Unity 에셋 메타데이터](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/import-assets/asset-metadata), [Unreal Asset Registry](https://dev.epicgames.com/documentation/en-us/unreal-engine/asset-registry-in-unreal-engine) | 카탈로그 ID와 경로 분리, 내용 해시, 중복 원본과 역참조 조회, 프리팹 재사용 | 임포트는 PNG, JPG, 자체 포함 GLB, WAV, Vorbis OGG, TTF, OTF에 한정한다. |
| [Unreal Control Rig](https://dev.epicgames.com/documentation/en-us/unreal-engine/animating-with-control-rig-in-unreal-engine) | 본·관절 키, IK, 소켓과 스킨 포즈를 틱별로 샘플링 | 임의 캐릭터 자동 스키닝과 리타게팅은 지원하지 않는다. |
| [Unity Visual Effect Graph](https://docs.unity3d.com/kr/current/Manual/com.unity.visualeffectgraph.html), [Unreal Niagara](https://dev.epicgames.com/documentation/en-us/unreal-engine/getting-started-in-niagara-effects-for-unreal-engine) | 입자 생성·수명·색·속도와 소켓을 명시하고 이벤트로 재생 | CPU 기반 입자 모델이다. GPU 노드 그래프를 가져올 수 없다. |
| [Unreal Landscape Splines](https://dev.epicgames.com/documentation/unreal-engine/landscape-splines?application_version=4.27) | 지형 브러시, 도로 곡선, 반복 배치, 지역별 접점과 경사 검사 | 높이를 충돌 상자로 굽는다. 정밀 곡면과 navmesh는 없다. |
| [UMG 이벤트](https://dev.epicgames.com/documentation/unreal-engine/umg-events-in-unreal-engine?lang=en-US) | 위젯에 동작을 연결하고 화면 단계, 버튼, 규칙과 상태 변화를 재생 | 화면 정규화 좌표를 쓴다. 임의 UI 스크립트는 실행하지 않는다. |

## AI 편집 예시

Unity 자료를 사용할 때는 [Unity 에셋 가져오기](unity-import.md)에서 패키지와 리소스를 검색합니다. 기존 프로젝트는 `unity_import`로 등록하고, 기획서로 새 게임을 생성할 때는 `unity import --stage`로 필요한 파일만 먼저 준비합니다.

다음은 PowerShell 7에서 실행한다. 모든 경로는 저장소 루트를 기준으로 쓴다. 명령 인자는 JSON 문자열, `@파일경로`, 표준 입력을 뜻하는 `-` 중 하나로 준다. 조회는 `revision`과 `result`를 돌려준다. 후보·적용·이력·문서·작업은 최상위 객체 또는 배열을 돌려준다.

```powershell
$re = ".\target\release\rengine.exe"
$project = "Projects/Signal"
$state = & $re call $project get_project | ConvertFrom-Json
$batch = @{
  base_revision = $state.revision
  operations = @(
    @{op="set"; collection="actors"; id="patrol"; path="/color"; value="#ff8648"}
    @{op="set"; collection="ui"; id="clock"; path="/font_size"; value=23}
    @{op="translate"; ids=@("patrol"); by=@(0,0,-0.25); snap=0.25}
  )
}
$plan = $batch | ConvertTo-Json -Depth 10 | & $re call $project plan_changes - | ConvertFrom-Json
if (!$plan.valid) { throw ($plan.diagnostics -join "`n") }
$argsJson = @{candidate=$plan.candidate} | ConvertTo-Json
& $re call $project validate_candidate $argsJson
& $re call $project verify_game $argsJson
if ($LASTEXITCODE -eq 0) { & $re call $project apply_changes $argsJson }
```

`apply_changes`가 패키지를 갱신하지는 않는다. `build`를 실행하면 같은 입력과 시나리오를 검사하고 새 폴더에 현재 빌드의 실행 파일을 복사한다. 독립 실행 파일이 패키지 폴더에서 입력을 재생하고, 결과가 편집기에서 관측한 이벤트·종료 상태·틱과 일치하는지 확인한다. 최적화 여부는 편집기 실행 파일의 빌드 프로필을 따른다. 운영체제 간 교차 빌드는 지원하지 않는다.

### 안전한 재시도와 복구

- 후보는 원본 리비전과 기획 문서 목록 해시를 담는다. 후보 바이트를 수정하거나 기획서를 외부에서 바꾸면 기존 후보 적용이 거부된다. 원본 리비전을 다시 조회하고 원하는 명령으로 재계획한다.
- 실패한 입력 재생은 최종 위치와 목표 수, 다음에 필요했던 이벤트, 마지막 장애물 ID를 보고한다. `query_space`로 위치와 폭, `observe_view`로 가린 객체와 화면을 조회한다.
- 동일 후보를 두 번 적용해도 적용 직후 리비전에서는 새 리비전이 생기지 않는다. `history`로 찾은 이전 해시를 `revert_changes`의 `restore`에 넣고 현재 해시를 `base_revision`으로 보낸다. 복원한 내용은 새 리비전에 기록한다.
- `revise`가 기존 회귀 시나리오와 주 리플레이의 이벤트 기대값을 지운 경우에는 후보를 거부한다. 장르나 승리 조건을 바꿀 때는 `plan_changes`에서 그 변경을 명시하고 새 검증 조건을 함께 작성한다.

### 회귀 조건

`scenarios`에 이름 있는 입력 시나리오를 더한다. 각 항목에 `id`, `replay`와 필요한 완료 조건을 설정한다. `score`, `health`, `goals`는 마지막 틱의 값, `flags`는 필요한 플래그, `present`와 `absent`는 해당 틱에 활성 상태여야 하거나 사라져야 할 액터 ID다. `widgets`는 화면에 표시되는 위젯 ID 목록이다. 텍스트가 실제로 읽히는지는 PNG를 검토한다. [신호탑 시나리오](../examples/signal.md)에는 첫 번째 목표에서 방벽이 없어지는 조건과 시간 만료·실패·재시작 조건이 있다.

## 로컬 MCP

아직 게임이 없는 작업 폴더에서는 `create_project`에 `markdown` 문자열을 전달한다. 반드시 `rengine` 명령 블록을 포함해야 하며 서버는 별도의 모델을 호출하지 않는다. 생성 후 같은 연결에서 조회, 편집, 검증과 패키징을 진행한다. 기존 `game.json`을 덮어쓰지 않는다.

Codex CLI에서 아래와 같은 서버 항목을 사용한다. 예시 경로를 실제 프로젝트에 맞게 조정한다. 실행 파일은 프로젝트 하나에 고정된 stdio 서버다. `rengine tools`로 각 입력 스키마를 읽는다.

```toml
[mcp_servers.rengine]
command = 'D:\Works\Rust\REngine\target\release\rengine.exe'
args = ['mcp', 'D:\Works\Rust\REngine\Projects\Signal']
```

`get_project` → `list_design_docs` / `read_design_doc` → `query_scene` / `query_assets` → `plan_changes` → `validate_candidate` → `verify_game` → `apply_changes` → `build_game` 순서로 작업한다. 지형 변경은 `check_terrain`도 수행한다. [장기 작업](jobs.md)은 ID를 저장해 두면 MCP 재연결 뒤에도 진행 상황을 확인할 수 있다. `observe_view`에 `capture:true`를 넣으면 이미지 지원 클라이언트에 실제 PNG가 전달된다.

## 현재 적용 범위

2D 탑다운·플랫포머, 3D 1인칭·3인칭, 두 구역 배달과 비어 있는 씬에서 시작할 수 있다. 게임은 선언된 액터, 입력, 이벤트, 애니메이션과 시나리오 범위에서 제작한다. 구역 스트리밍은 액터를 메모리의 대기 상태와 ECS 사이에서 옮긴다. 별도 디스크 스트리밍, 네트워크 멀티플레이, 임의 코드 플러그인 컴파일과 상점 제출은 구현 범위 밖이다. 등록되지 않은 장르의 완성도나 기획 의도 충족을 리플레이 하나로 보증하지 않는다.
