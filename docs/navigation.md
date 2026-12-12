# AI의 이동 경로 탐색

`find_route`는 평면에서 플레이어가 장애물을 피해 통과할 경로를 찾는다. `topdown`은 XY 평면, `first_person`과 `third_person`은 XZ 평면을 사용한다. 입력 재생을 요청하면 같은 프로젝트의 실제 이동·충돌·이벤트 시스템으로 결과를 확인한다.

## 목표로 가는 입력 만들기

기본 예제의 첫 번째 목표를 찾고 재생한다.

```powershell
$project = "target/Signal"
$request = '{"target":"relay-1","cell":0.5,"replay":true}'
$route = rengine call $project find_route $request | ConvertFrom-Json
$route.result.waypoints
$route.result.verification
```

경로의 통과 여부와 실제 도착을 따로 확인한다. `found`가 참이고 `verification.status`가 `passed`일 때 반환된 입력을 같은 리비전에서 다시 실행할 수 있다.

```powershell
if ($route.result.verification.status -eq "passed") {
    $inputPlan = @{
        replay = $route.result.replay
        revision = $route.revision
        include_actors = $true
    } | ConvertTo-Json -Depth 24 -Compress
    $inputPlan | rengine call $project run_playtest -
}
```

후보에서 탐색할 때는 두 요청 모두 `revision` 대신 같은 `candidate` 해시를 지정한다. 이 탐색은 원래 기획서의 완료 조건, 게임의 기본 재생 시나리오와 저장된 씬을 변경하지 않는다.

## 입력

| 필드 | 뜻 |
| --- | --- |
| `target` 또는 `to` | 목적지 액터 ID 또는 월드 좌표 `[x,y,z]` 중 하나를 지정한다. 목적지는 출발점과 같은 평면으로 투영한다. |
| `from` | 출발 중심점. 기본값은 플레이어 시작 위치다. |
| `size` | 통과해야 하는 이동체의 양수 전체 크기 `[폭,높이,깊이]`. 기본값은 플레이어 크기다. |
| `cell` | 탐색 격자 간격. 기본 0.5, 허용 범위 0.01~1,000 월드 단위 |
| `max_nodes` | 펼칠 격자점 수의 상한. 기본 12,000, 허용 범위 1~50,000 |
| `replay` | 참일 때 이동 입력을 만들고 재생한다. 기본은 거짓이다. |

탐색은 플레이어 반폭만큼 장애물의 경계를 넓혀 통과 폭을 검사한다. 출발점을 원점으로 네 방향 A* 탐색을 수행하며, 이동 구간 전체를 검사해 격자보다 얇은 벽도 감지한다. 마지막 구간은 지정한 좌표까지 이어지고, 대각선의 두 축을 어떤 순서로 움직여도 안전한 영역 안에서 경유점을 줄인다. `distance`는 반환한 경로의 월드 단위 길이다. 격자 간격에 따라 다른 통로를 선택할 수 있으며 최단 거리 보장은 없다.

## 진단을 이용한 수정

- `start_inside_solid`, `destination_inside_solid`이면 `blockers`의 객체 ID로 충돌체 위치와 크기를 확인한다. 벽과 상호작용하려면 벽의 중심 대신 접근 가능한 앞쪽 지점을 `to`에 지정한다.
- `unreachable_on_grid`이면 출발점에서 갈 수 있는 격자 영역을 모두 확인한 상태다. 좁은 문을 통과하지 못했다면 이동체 폭과 그 주변의 실제 간격을 확인한 뒤 `cell`을 줄여 본다.
- `node_limit` 또는 `probe_limit`은 탐색 한도 도달을 뜻한다. 요청당 최대 400만 번의 장애물 검사를 수행한다. 먼 목표를 중간 지점으로 나누거나, 단순한 구간에서 `cell`을 늘린다.
- `blockers`는 탐색 과정에서 만난 장애물의 ID를 최대 32개 보여 준다. 경로가 있어도 우회했던 벽이 포함될 수 있다. `expanded`와 `probes`는 이번 탐색에서 펼친 격자점 수와 장애물 검사 횟수다.
- 입력을 재생할 때 60Hz 이동 속도와 시작 방향을 반영한다. 목적지 오차 0.03 이내 또는 대상의 수집·목표·출구 이벤트를 확인하고 패배하지 않았으면 `passed`다. `failed`이면 `actual`, `last_blocker`, `phase` 또는 `reason`을 먼저 읽는다. 출발점이나 크기가 실제 플레이어와 다르거나 재생이 10,800틱 또는 액터 수와 틱 수의 곱 500만을 넘으면 `skipped`로 표시한다.

초기 배치에서 보이는 `solid`를 검사한다. 이동 플랫폼, 구역 로딩과 이벤트로 생기는 변화는 재생에서만 반영된다. 지면의 연속성, 단차, 추락 위험, 피해 구간과 차량 전환은 평면 탐색으로 판정할 수 없다. 플랫포머의 점프 궤적은 별도의 입력 시나리오를 작성한다. [Viewport와 공간 질의](viewport.md)에서 구간별 충돌과 가림을 확인할 수 있다.
