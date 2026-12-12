# REngine 비동기 작업

CLI와 stdio MCP는 같은 프로젝트의 `.rengine/jobs/`에서 작업을 관리한다. 입력 재생, 캡처, 검증, 미리보기, 패키징을 제출한 뒤 세션을 닫아도 별도 작업자가 계속 실행된다. 새 세션에서 같은 ID로 상태와 결과를 읽는다.

## 실행 예제

```powershell
$project = "target/Signal"
$request = @{
    request_id = "signal-view-12-v1"
    tool = "observe_view"
    arguments = @{ tick = 12; capture = $true }
} | ConvertTo-Json -Depth 12 -Compress
$job = $request | rengine call $project start_job - | ConvertFrom-Json
$poll = @{ id = $job.id; wait_ms = 5000 } | ConvertTo-Json -Compress
do {
    $job = $poll | rengine call $project get_job - | ConvertFrom-Json
} while ($job.status -in "queued","running","cancelling")
$job.status
$job.error
$job.result.frame
rengine call $project list_jobs '{"offset":0,"limit":20}'
```

MCP 도구에 같은 JSON 객체를 보내면 동일하게 동작한다. `start_job`의 `tool`은 아래 이름 중 하나다. `arguments`를 생략하면 빈 객체를 쓴다. 실행 파일 경로나 임의 명령을 지정할 수 없다.

| 작업 | arguments에 넣을 수 있는 필드 | 완료 시 확인할 내용 |
| --- | --- | --- |
| `run_playtest` | `replay`, `tick`, `include_actors` | 마지막 틱, 게임 상태, 이벤트 |
| `observe_view` | `tick`, `capture` | 화면 좌표, 가림 표본, HUD, 캡처를 요청했으면 PNG 경로와 해시 |
| `verify_game` | `ticks`, `capture` | 게임 검증 결과 |
| `autoplay` | `runs`, `seed`, `budget`, `shots`, `capture`, `fix` | [목표 탐색, 변형 입력, 재현 및 수정 후보 비교](autoplay.md) |
| `preview` | 없음 | Markdown 검토 파일 경로 |
| `build_game` | 없음 | 패키지 경로와 독립 실행 결과 |

모든 작업의 `arguments`에서 `revision`으로 현재 리비전을 고정할 수 있다. `autoplay` 이외에는 `revision` 대신 검토 중인 `candidate`를 지정할 수 있다. 둘 다 생략하면 제출 시점의 현재 리비전을 고정한다. `request_id`는 사용자가 정하는 중복 방지 키다. 같은 도구와 같은 인자로 이 키를 다시 제출하면 기존 상태를 반환하며 새 프로세스를 시작하지 않는다. 다른 인자로 재사용하면 충돌 오류가 발생한다.

## 진행 상태와 재시도

| 도구 | 입력 | 동작 |
| --- | --- | --- |
| `get_job` | `id`, 선택 `wait_ms` | 현재 상태 또는 최대 30초 대기 후 상태를 반환한다. 성공한 도구의 결과는 `result`, 실행한 버전은 `revision`에 있다. |
| `list_jobs` | 선택 `offset`, `limit` | 최근 생성 순으로 결과 본문을 제외한 목록을 반환한다. 기본 50건, 최대 200건이다. 손상된 기록은 `diagnostics`에 표시한다. |
| `cancel_job` | `id` | 대기 중인 작업은 즉시 `cancelled`로 바꾼다. 실행 중이면 `cancelling`으로 전환하고 작업자가 실제 취소 결과를 기록한다. |
| `retry_job` | `id` | `failed`, `cancelled`, `interrupted` 작업의 입력을 다시 검사한다. 같은 ID의 시도 번호를 올려 처음부터 실행한다. |

```powershell
$id = @{ id = $job.id } | ConvertTo-Json -Compress
$id | rengine call $project cancel_job -
$id | rengine call $project get_job -
$id | rengine call $project retry_job -
```

실행 중인 입력 재생은 작업자가 직접 시작한 재생 프로세스만 종료한다. 파일 생성이 시작된 다른 작업은 안전하게 마무리한다. 이미 완료된 동작을 되돌리지 않으며 취소가 늦으면 원래 결과와 함께 `cancel_requested: true`, `cancellation: "too_late"`를 기록한다. `cancelling` 중에는 재시도하지 않는다.

작업자는 실행 전후에 고정한 리비전과 기획 문서 해시를 확인한다. 재시도 시 입력이 다르면 현재 프로젝트를 확인하고 새 `request_id`로 제출한다. 실행 도중 파일이 바뀌어 실패한 경우 이미 생성된 산출물이 있을 수 있다.

작업 기록은 임시 파일에 쓴 뒤 한 번에 교체한다. 별도 파일 잠금으로 실행 중인 작업자와 중단된 작업자를 구분한다. 실행 중 프로세스가 종료되면 다음 조회에서 `interrupted`로 기록한다. 작업자가 대기 상태를 인수하기 전에 종료됐을 때는 60초 뒤부터 중단으로 판정한다. 재시도 전의 기록은 `.rengine/jobs/<id>.<시도 번호>.json`에 남는다.
