# Phase 2. 2D 씬 편집과 검증 CLI

[REngine 개발 현황](../ai-first-game-engine-design.md#10-rengine-개발-phase) · 선행 [Phase 1](phase-1.md)

## 상태

- 완료

## 목표

AI가 Demo1의 적 스폰 지점을 편집하고, 저장·재로드한 씬으로 시작한 전투에서 실제 등장 좌표를 확인한다.

## 개발 순서

1. 프로젝트와 기획 문서 조회, 안정적인 객체 ID, 좌표 단위와 수정 가능 필드를 포함한 2D 편집 스키마를 구현한다. 스프라이트와 타일을 임포트하고 카탈로그에서 프리팹의 에셋 출처와 참조를 조회한다.
2. Demo1 코드의 스폰 좌표를 편집용 씬 데이터로 옮긴다. CLI로 스폰 지점을 조회해 후보 World에서 변경하고, 프리팹 참조와 이동 가능 바닥을 검사한다. 막힌 위치는 객체 ID와 좌표가 포함된 진단으로 반환한다.
3. 후보 씬을 저장·재로드해 같은 ID를 조회한 다음, 별도 플레이 World에서 변경 좌표의 등장 이벤트와 첫 처치 프레임을 확인한다. 후보 해시와 기준 리비전을 검사해 적용하며, 되돌리기는 새 리비전으로 기록한다.
4. Windows 릴리스 패키지를 생성하고 별도의 실행 경로에서 타이틀 → 플레이 → 결과를 확인한다.

## 완료 기준

- [x] AI가 CLI로 적 스폰 위치를 수정한다. 잘못된 위치를 진단으로 찾아 고치고, 변경된 위치의 적 등장과 첫 처치를 재생으로 확인한다.
- [x] 저장·재로드 후 객체 ID와 참조가 유지된다. 같은 프리팹의 두 인스턴스는 각자의 ID와 내부 참조를 유지하며, 플레이 HP와 처치 수는 세션에 기록된다.
- [x] 후보 적용과 되돌리기에서 리비전·해시 검사가 동작한다.
- [x] 별도 경로에서 Windows 패키지를 실행해 타이틀부터 결과까지 확인한다.

## 실행

Demo1의 `Scenes/arena.json`은 최초 리비전의 스폰 순서, 월드 좌표, 프리팹 ID와 인스턴스별 마커 참조를 보관한다. 편집 CLI는 후보 Bevy World에서 스폰 Transform을 바꾸고 안정 ID를 다시 직렬화한다. 플레이는 후보 또는 현재 리비전을 별도 World로 로드한다. 벽 검사에는 실제 바닥 경계와 크롤러 반경을 사용한다.

```powershell
cd Projects/Demo1
cargo build --locked
$exe = './target/debug/residual-current.exe'
& $exe scene project
& $exe scene design
& $exe scene schema
& $exe scene assets
& $exe scene query port-01

$head = (& $exe scene project | ConvertFrom-Json).head
& $exe scene propose $head.revision port-01 470 -100 target/blocked.candidate.json
& $exe scene validate target/blocked.candidate.json
& $exe scene propose $head.revision port-01 -400 -100 target/fixed.candidate.json
& $exe scene inspect-candidate target/fixed.candidate.json port-01
$checked = & $exe scene validate target/fixed.candidate.json | ConvertFrom-Json
& $exe playtest first-kill --candidate target/fixed.candidate.json --out target/scene-replay
$applied = & $exe scene apply target/fixed.candidate.json $checked.candidate_hash | ConvertFrom-Json
& $exe scene revert $applied.revision $applied.scene_hash $head.revision
```

출력 파일과 재생 폴더는 새 경로를 사용한다. `validate`는 막힌 객체의 ID와 시도 좌표를 JSON으로 반환하고 실패 종료 코드를 기록한다. 재생 결과에는 실제 적 엔티티가 생성된 틱·좌표, 후보 해시, 첫 처치의 HP·처치 수와 카메라 프레임이 들어간다. `apply`는 후보 해시, 기준 리비전과 기준 씬 해시를 검사한 뒤 변경을 적용한다. 적용·되돌리기 이력과 현재 씬은 프로젝트의 `.rengine/scene-history.json`에 저장한다. `scene --project <경로>`로 복사한 프로젝트에서 적용을 검증할 수 있다.

```powershell
cargo build --locked --release
& ./target/release/residual-current.exe scene package-windows ../../target/demo1-release
cd ../../target
& .\demo1-release\residual-current.exe playtest window-smoke --out demo1-window-report.json
```

패키징 시점의 씬을 실행 파일 옆 `Scenes/arena.json`으로 내보낸다. 스프라이트와 타일 PNG는 실행 파일에 내장하고 출처 문서는 패키지에 포함한다. `window-smoke`는 실제 Windows 창에서 Enter 입력으로 타이틀에서 전투를 시작하고 결과가 표시될 때까지 진행한다. 창 크기, 씬 리비전·해시, 화면별 상태를 JSON으로 저장한다. 직접 플레이하려면 패키지 실행 파일을 인자 없이 실행한다.

## 검증 결과

- `cargo fmt --check`, `cargo check --locked --offline`, `cargo test --locked --offline`이 통과했다. 전투·재도전 흐름과 규칙 기한 초과를 확인하는 기존 테스트 2개가 통과했다.
- 후보의 `port-01`을 `(470, -100)`으로 옮기자 `blocked_spawn`이 객체 ID와 좌표를 반환했다. `(-400, -100)`으로 고친 후보는 진단 없이 통과했다. 저장 후 `port-01/marker`와 `port-02/marker`는 각각 자기 스폰 객체를 참조했다.
- 후보 재생에서 `port-01`의 크롤러가 10틱에 `(-400, -100)`에 나타났다. 118틱의 첫 처치 상태는 HP 100과 처치 수 1을 기록했고, 960×544 프레임의 관측 틱과 일치했다. 3,600틱 결과는 생존, HP 12, 처치 수 65였다. [후보 재생 결과](../../target/phase2-edit-check/replay/first-kill-01/result.json) · [첫 처치 프레임](../../target/phase2-edit-check/replay/first-kill-01/first-kill.png)
- 복제한 프로젝트에서 리비전 0의 후보를 리비전 1로 적용했다. 막힌 후보, 다른 후보 해시, 기준 리비전이 지난 후보는 거부됐다. 같은 적용 요청을 재시도하자 리비전 1이 반환됐다. 되돌리기는 잘못된 현재 리비전과 씬 해시를 각각 거부했고, 올바른 요청은 리비전 2에서 초기 씬 해시를 복원했다. [리비전 기록](../../target/phase2-edit-check/.rengine/scene-history.json)

- Windows 릴리스 빌드에서 수정 좌표를 포함한 리비전 3을 패키징했다. 프로젝트 밖의 `target` 작업 경로에서 패키지의 960×544 게임 창을 실행해 타이틀 → 전투 → 3,024틱 사망 결과를 확인했다. 같은 패키지의 입력 재생은 10틱의 `(-400, -100)` 스폰과 3,600틱 생존 결과를 기록했다. [Windows 창 검증](../../target/demo1-window-report.json) · [패키지 재생 결과](../../target/demo1-release-replay/first-kill-01/result.json)

## 개발 로그

- **2026-12-06 · 계획 작성.** Demo1의 코드 기반 스폰 지점을 첫 편집 대상으로 정했다. 씬 편집과 패키지 검증은 시작 전이다.
- **2026-12-07 · 후보 편집과 Windows 패키지 검증 완료.** 스폰 좌표를 씬으로 옮기고 후보 World의 진단, 프리팹 참조, 플레이 관측과 리비전 이력을 연결했다. 릴리스 패키지에서 실제 창 흐름과 수정한 위치의 적 스폰을 확인했다.
