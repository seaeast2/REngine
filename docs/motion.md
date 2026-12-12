# REngine 리깅과 이펙트 편집

`sample_motion`으로 한 틱의 관절과 파티클 배치를 확인한 뒤 같은 틱의 [Viewport](viewport.md)로 화면을 검토한다. 저장된 액터의 시작 자세를 기준으로 계산하므로 이동이나 이벤트가 영향을 주는 장면은 입력 재생도 함께 확인한다.

## 예제

아래 배열을 `plan_changes` 요청의 `operations`에 넣는다. `base_revision`에는 현재 프로젝트 리비전을 쓴다. 예시는 `player`라는 액터가 있는 프로젝트에서 어깨 관절과 신호등을 부착하고 끝의 소켓에 작은 빛 입자를 반복해서 만든다.

```json
[
  {
    "op":"add", "collection":"effects",
    "value":{
      "id":"glow","seed":41,"count":6,"lifetime":30,"period":40,
      "velocity":[0,1,0],"spread":[0.5,0.25,0],"gravity":[0,-1,0],
      "size":0.12,"end_size":0.02,"color":"#FFE492","end_color":"#FF883300"
    }
  },
  {
    "op":"add", "collection":"rigs",
    "value":{
      "id":"signal",
      "bones":[
        {"id":"shoulder","offset":[0,0.4,0],"center":[0,0.3,0],"size":[0.08,0.6,0.08],"color":"#51B4BF"},
        {"id":"light","parent":"shoulder","offset":[0,0.6,0],"size":[0.23,0.23,0.23],"color":"#FFD04D"}
      ],
      "clips":[{"id":"wave","duration":120,"looping":true,"tracks":{
        "shoulder":[{"tick":0,"rot":[0,0,-30]},{"tick":60,"rot":[0,0,30]},{"tick":120,"rot":[0,0,-30]}]
      }}],
      "sockets":[{"id":"tip","bone":"light","offset":[0,0.12,0],"effect":"glow"}]
    }
  },
  {"op":"set","collection":"actors","id":"player","path":"/rig","value":"signal"},
  {"op":"set","collection":"actors","id":"player","path":"/clip","value":"wave"}
]
```

후보를 검증하고 적용한 후 다음 세 명령으로 리그 원점, 액터 위치, 파티클 단독 재생을 비교할 수 있다. 프로젝트 경로에 맞게 `$project`를 지정한다.

```powershell
rengine call $project sample_motion '{"rig":"signal","clip":"wave","tick":30}'
rengine call $project sample_motion '{"actor":"player","tick":30}'
rengine call $project sample_motion '{"effect":"glow","tick":15}'
```

첫 명령에서 `sockets.tip.pos`는 오차 범위 안에서 `[0,1.12,0]`이다. 액터를 지정하면 위치와 회전을 반영한다. 응답의 `bones`와 `sockets`는 ID별 관절과 부착점, `parts`는 뷰포트가 그리는 부품과 입자의 중심·크기·색상이다. 회전 결과는 XYZW 순서의 쿼터니언이다.

## 키와 이펙트 수정

```json
[
  {"op":"set","collection":"rigs","id":"signal","path":"/clips/0/tracks/shoulder/1/rot","value":[0,0,45]},
  {"op":"set","collection":"effects","id":"glow","path":"/color","value":"#95E8FF"}
]
```

- 배열을 편집할 때는 먼저 대상 리그의 클립 순서와 키 시각을 읽는다. 한 클립의 키는 0에서 `duration` 사이의 정수 틱으로 오름차순 정렬한다. 초당 60틱이며 반복 클립은 끝에서 0틱으로 돌아간다. 반복 경계가 튀지 않게 하려면 마지막 키를 첫 키와 맞춘다. 빈 클립 ID는 기본 자세다.
- 본을 부모부터 등록한다. `offset`은 부모 관절 기준 위치, `rot`는 XYZ 각도(도), `center`는 관절 좌표계 안의 상자 중심이다. `size`는 월드 단위의 전체 길이이며 전부 0이면 관절만 남긴다. 프레임별 이동량과 회전량은 본의 기본 자세에 더한다. 위치는 선형, 회전은 최단 호를 따라 보간한다. 키에 `hold:true`를 두면 다음 키까지 유지된다.
- `effect`를 액터나 소켓에 연결하면 현재 중심에서 `period`마다 입자가 재생된다. 이벤트로 재생할 때는 한 번만 발생한다. 같은 `seed`에서 같은 확산 속도를 얻으며 속도는 월드 단위/초, 중력은 월드 단위/초²이다. 크기와 RGBA는 수명에 따라 보간한다. 단일 효과의 입자 수는 1~256개, 수명은 1~36,000틱이고 주기는 수명 이상이다.
- 하나의 리그에 본 512개, IK 제약 32개, 소켓 64개까지 둔다. 소켓에서 동시에 만드는 입자의 합은 1,024개 이하다. 순환 계층, 없는 본·클립·효과 ID, 중복 키와 잘못된 색은 후보 진단에서 확인한다.

## 두 관절 역운동학

세 관절을 다음과 같이 연결한다. 손의 목표점은 액터 로컬 좌표 `[1,0,1]`이고 팔꿈치가 향할 쪽은 +Y다.

```json
{
  "id":"arm",
  "bones":[
    {"id":"shoulder"},
    {"id":"elbow","parent":"shoulder","offset":[0,1,0]},
    {"id":"hand","parent":"elbow","offset":[0,1,0]}
  ],
  "ik":[{"tip":"hand","target":[1,0,1],"hint":[0,1,0]}]
}
```

키를 적용한 뒤 `ik` 순서대로 두 구간의 길이를 유지하며 끝점을 계산한다. 목표가 사정거리 밖이면 닿을 수 있는 가장 가까운 지점까지 뻗는다. `target_bone`을 지정하면 `target`은 해당 본의 좌표계에서 계산한다. 독립적인 목표 본에 키를 추가하면 손이 경로를 따라간다. 위 예제의 본은 보이지 않으므로 `sample_motion`으로 먼저 확인하고 필요한 본에 크기와 색을 부여한다.

## GLB에서 리그 추출

```json
[
  {"op":"import_asset","value":{"id":"hero","path":"assets/hero.glb"}},
  {"op":"extract_rig","asset":"hero","skin":0,"id":"avatar"}
]
```

카탈로그의 `metadata.details`에서 씬·노드·메시·재질·스킨·애니메이션 인덱스를 확인한다. GLB 2.0 파일은 단일 내장 버퍼와 내장 이미지를 사용하며 외부 URI와 sparse 접근자는 지원하지 않는다. `extract_rig`는 지정한 스킨의 관절과 조상 노드를 부모부터 복사한다. 고유 ID에 원본 인덱스를 붙이고 각 본의 `source_node`에 원본 GLB의 노드 인덱스를 저장한다.

3D 액터에 `asset`을 `hero`, `rig`를 `avatar`, `clip`을 추출한 클립 ID로 지정한다. 뷰포트는 원본 스킨의 정점 가중치를 유지하고 각 본의 로컬 자세를 GLB 노드에 적용한다. 모델 없이 리그만 연결하면 작은 상자로 관절을 확인할 수 있다. 3D의 추출 리그와 소켓은 액터의 `size`를 모델의 축별 배율로 해석한다. 일반 강체 리그는 `size`와 무관하게 월드 단위를 쓴다.

추출 전에 스케일을 1로 굽고 평행이동과 회전 채널을 32비트 실수로 저장한다. 선형 또는 계단식 보간을 지원하며 한 본에서는 두 방식을 섞지 않는다. 초를 60Hz로 반올림할 때 키가 겹치면 추출이 중단된다. 확대·축소와 모프, 3차 스플라인이 필요한 채널은 외부 도구에서 지원 형식으로 변환해야 한다.

### 스킨 메시로 동작 확인

[통합 테스트](../crates/rengine-editor/tests/glb.rs)는 정점 가중치와 회전 키가 있는 신호등 GLB를 직접 만든다. 에셋 임포트, 리그 추출, 후보 조회, 저장 후 소켓 좌표, 플레이 완료를 검사한다. 다음 PowerShell 예시는 검증한 프로젝트를 새 디렉터리에 보존한다.

```powershell
$project = Join-Path (Get-Location) ("target/probes/glb-" + [guid]::NewGuid())
$env:RENGINE_EXPORT_PROBE = $project
try {
    cargo test -p rengine-editor --locked --no-default-features --test glb -- --nocapture
} finally {
    Remove-Item Env:RENGINE_EXPORT_PROBE
}
```

렌더링 기능이 포함된 `rengine` 실행 파일에서 아래 명령을 실행한다. 두 프레임은 같은 카메라를 사용한다. 청록색 받침대는 고정되고 주황색 신호 막대가 수직에서 왼쪽 수평 방향으로 돌아가는지 비교한다.

```powershell
rengine call $project observe_view '{"tick":1,"capture":true}'
rengine call $project observe_view '{"tick":30,"capture":true}'
```

[Unity의 두 관절 IK](https://docs.unity.cn/Packages/com.unity.animation.rigging%401.3/manual/constraints/TwoBoneIKConstraint.html)에서 목표점과 팔꿈치 방향 제어를, [Unreal의 Animation Notifies](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-notifies-in-unreal-engine)에서 소켓과 이펙트 연결을 참고했다. 파일 구조는 [Khronos glTF 2.0 명세](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html)를 따른다.
