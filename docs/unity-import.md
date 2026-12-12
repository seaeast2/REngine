# Unity 리소스를 REngine 게임에 쓰기

원본 패키지에서 선택한 파일을 읽어 REngine 프로젝트의 `assets/unity/`에 복사하거나 변환한다. Unity 설치나 로그인 없이 동작한다. 패키지 안에 있는 C# 스크립트, DLL, 셰이더나 설치 프로그램은 실행하지 않는다. 원본은 수정하지 않는다.

## 시작 창에서 선택하기

1. 기존 게임에 추가하려면 먼저 프로젝트 폴더 또는 `game.json`을 시작 창에 놓는다. 열린 게임이 없으면 가져오기를 확정한 시점에 원본 옆의 새 `.rengine` 폴더에 미리보기 게임을 만든다. 같은 이름의 프로젝트가 있으면 번호를 붙인다.
2. `.unitypackage` 또는 `.zip`을 창에 놓고 지원 항목을 확인한다. 화살표 좌우로 12개씩 넘기고 상하로 이동한다. 마우스로 행을 선택할 수도 있다.
3. Enter로 선택 파일 하나를 가져온다. Ctrl+Enter는 버튼에 적힌 연속 범위를 최대 100개씩 처리한다. 현재 페이지의 12개보다 많을 수 있다. 새로 추가한 프로젝트에서 첫 이미지 또는 모델 최대 3개를 수집 목표로, 첫 오디오를 목표 획득음으로 연결한다. 기존 게임에서는 에셋만 등록한다.
4. Esc로 목록을 닫고 F5로 플레이하거나 F6으로 배치를 확인한다. 실제 게임에서 사용할 액터의 `asset`과 이벤트의 `sound`에 에셋 ID를 연결한다. F8은 등록된 리소스가 포함된 실행 패키지를 만든다.

## Warehouse에서 찾기

예시는 Windows PowerShell 7에서 저장소 루트를 기준으로 한다. 배포 ZIP을 풀어 사용하는 경우 첫 줄의 실행 파일을 `.\rengine.exe`로 바꾼다.

```powershell
$re = '.\target\release\rengine.exe'
$warehouse = 'D:\Works\Unity\Warehouse'
& $re unity scan $warehouse --search Pumpkins
$pack = Join-Path $warehouse 'Synty\POLYGON_Pumpkins_Unity_Package_2020_3.unitypackage'
& $re unity list $pack --supported --kind model
& $re unity import $pack Projects/Pumpkins --kind model --limit 2
& $re call Projects/Pumpkins query_assets '{"tag":"unity"}'
& $re play Projects/Pumpkins
```

`scan`은 파일명과 크기만 읽는다. `list`와 `import`는 단일 Unity 패키지, ZIP 또는 이미 풀어 놓은 Unity의 `Assets` 폴더를 입력으로 받는다. ZIP의 1단계 내부에 있는 Unity 패키지도 인식한다. 그 안의 파일은 `내부파일.unitypackage!/Assets/...`로 표시한다. 중첩 ZIP은 별도로 연다.

| 선택 옵션 | 의미 |
| --- | --- |
| `--search 단어` | 경로에서 대소문자를 구분하지 않고 검색 |
| `--kind image\|sprite\|model\|audio\|font` | 리소스 종류 한 가지 |
| `--path "목록의 경로"` | 정확히 해당 파일 또는 스프라이트 하나 |
| `--supported` | 목록에서 가져올 수 있는 형식만 표시. 가져오기는 항상 이 순서로 동작 |
| `--offset N --limit N` | 0부터 시작하는 위치와 처리 개수. 기본 100개, 최대 500개 |
| `--inner "패키지명.unitypackage"` | ZIP 안에서 해당 패키지만 탐색 |
| `--texture "이미지 경로"` | 선택한 FBX에 적용할 단일 PNG 또는 JPEG. `none`은 자동 연결을 끔 |
| `--pivot fit` | FBX 전체의 중심을 원점으로 옮기고 가장 긴 변을 1로 맞춘다. 기본값이며 원래 비율을 유지한다. |
| `--pivot center` 또는 `--pivot ground` | 미터 단위를 유지하고 원점을 중심 또는 바닥 중심으로 옮긴다. `--pivot source`는 원본의 배치까지 유지한다. |
| `--fingerprint 목록지문` | 조회한 패키지가 바뀌었으면 가져오기 중단. 시작 창은 자동 적용 |
| `--license "출처와 조건"` | 전달한 설명을 카탈로그에 저장. 기본은 사용자 제공, 사용 조건 미확인 |
| `--replace` | 같은 ID의 내용이 바뀌었을 때 명시적으로 교체. 이전 버전은 이력 복원을 위해 유지 |

같은 패키지 파일명과 내부 경로는 동일한 ID로 연결된다. 내용과 태그가 같으면 기존 리비전을 유지한다. 결과의 `imported`, `skipped`, `failed`, `items`를 확인한다. 일부 파일만 실패하면 성공한 파일을 등록하고 실패 원인을 항목별로 돌려준다. 모든 항목이 실패하면 오류로 종료한다. `supported`는 확장자와 원본 크기를 기준으로 한 후보 수다. 실제 데이터의 손상 여부와 변환 성공 여부는 가져올 때 검사한다.

## 기획서로 새 게임을 만들기 전에 준비하기

```powershell
$project = 'Projects/Harvest'
& $re unity import $pack $project --stage --kind model --limit 2
& $re unity import (Join-Path $warehouse 'SFX/inventorysfxbundle_audio.zip') $project --stage --search BagClose1 --limit 1
& $re create .\수확게임.md $project
```

`--stage`는 아직 `game.json`이 없는 폴더에서 파일만 준비한다. 기획서에는 “3D 1인칭 게임에서 호박 모델을 목표로 사용하고 수집할 때 BagClose1 소리를 재생한다”처럼 용도를 적는다. 자유 서술 생성은 기획서와 에셋 카탈로그 정보를 Codex CLI에 전달한다. 원본 패키지나 이미지·음원 바이트는 해당 생성 요청에 포함하지 않는다. 오프라인으로 작업할 때는 Markdown의 `rengine` 블록 안에 `import_asset`과 액터·규칙 연결 명령을 직접 넣고 `create`에 `--offline`을 붙인다.

### 오프라인 예제 게임 만들기

[호박등 골목 제작 스크립트](../scripts/create-unity-harvest.ps1)는 Warehouse에 있는 Synty의 POLYGON Pumpkins, ANIMPIC STUDIO의 Poly Lite Halloween Pack, SFX의 inventorysfxbundle을 사용한다. 원본 패키지는 에디터 배포 ZIP에 포함되지 않는다. 스크립트가 파일을 선택해 변환하고 편집 명령이 담긴 `Harvest.md`를 만든 뒤 게임을 생성하고 독립 실행 파일까지 검증한다. 출력 폴더가 있으면 새 경로를 지정한다.

```powershell
./scripts/create-unity-harvest.ps1 -Warehouse 'D:\Works\Unity\Warehouse' -Project 'Projects/HarvestExample'
```

## AI에서 MCP로 사용하기

```toml
[mcp_servers.rengine]
command = 'D:\Works\Rust\REngine\target\release\rengine.exe'
args = ['mcp', 'D:\Works\Rust\REngine\Projects\Pumpkins']
env = { RENGINE_UNITY_WAREHOUSE = 'D:\Works\Unity\Warehouse' }
```

MCP의 외부 패키지 접근은 위 환경 변수로 지정한 폴더 아래의 ZIP과 Unity 패키지로 제한한다. 인자는 다음 순서로 작성한다.

1. `unity_packages`에 `{"search":"Pumpkins"}`를 보내 상대 경로를 찾는다.
2. `unity_list`에 `package`, `supported:true`, 선택한 `kind`를 전달한다. `items[].path`와 `fingerprint`를 읽는다.
3. `get_project`의 `revision`을 `base_revision`으로 사용한다. `unity_import`에 이 값과 `package`, `path`, `fingerprint`를 보낸다. 실제 파일과 등록 결과를 검증하고 게임의 입력 재생까지 성공하면 새 리비전이 적용된다.
4. `query_assets`와 `inspect_asset`으로 가져온 항목을 확인한다. `plan_changes`에서 액터의 `/asset`을 해당 ID로 설정하고 이미지의 원색을 유지하려면 `/color`를 `#ffffff`로 지정한다. `observe_view`와 `verify_game`으로 화면과 게임 진행을 검사한 후 `apply_changes`를 호출한다.

## 지원 범위

| 원본 | 게임에서 사용하는 결과 |
| --- | --- |
| PNG, JPEG | 원본 이미지. Unity의 복수 스프라이트 사각형 메타데이터가 있으면 원본과 별개로 잘라낸 PNG도 선택할 수 있다. |
| FBX | 기준 자세의 정적 GLB. 위치와 단위, 면, 법선, UV, 색상을 변환한다. 텍스트 프리팹에서 단일 메시와 머티리얼이 연결되고 기본 텍스처 GUID를 확정할 수 있으면 해당 이미지를 내장한다. 복수 재질, 셰이더, 스킨, 애니메이션은 그대로 변환되지 않는다. |
| 자체 포함 GLB | 기존 임포터의 검증과 [리그 추출](motion.md) 적용 |
| MP3, WAV, OGG | MP3는 PCM16 WAV로 변환한다. WAV와 Vorbis OGG는 원본을 사용한다. |
| TTF, OTF | 프로젝트 폰트로 등록한다. |

프리팹과 머티리얼은 연결 정보를 읽는 데 사용한다. Unity 장면·동작·스크립트 전체를 실행하거나 변환하지 않는다. 외부 파일을 참조하는 FBX 텍스처는 자동으로 내려받지 않는다. 파일 하나는 256MiB, FBX는 128MiB, FBX 단일 텍스처는 32MiB까지다. 하나의 작업에서 선택한 입력과 변환 결과는 각각 최대 512MiB다. ZIP 내부 Unity 패키지의 자동 조회 용량 합계도 512MiB다. 범위를 넘기면 파일을 나누어 가져오거나 독립 패키지를 선택한다. 이미지당 3,200만 픽셀과 패키지당 목록 20만 개 제한이 있다.

게임 패키지에 등록한 리소스가 복사되므로 실제 배포 전 각 에셋의 사용 조건과 포함할 파일을 확인한다. 카탈로그에서 제거하거나 리비전을 복원해도 원본과 이미 만들어진 변환 파일을 자동 삭제하지 않는다.
