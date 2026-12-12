"""Build the three bundled games, run AutoPlay, independently replay evidence and write a local dashboard."""
from argparse import ArgumentParser
from datetime import datetime
from html import escape
import json
from pathlib import Path
import subprocess
import sys
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ('chimes', 'signal', 'courier')


def invoke(exe, *args):
    command = [str(exe), *map(str, args)]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, encoding='utf-8', errors='replace')
    if result.returncode:
        raise RuntimeError(result.stderr[-1500:])
    return json.loads(result.stdout)


def test(args, name):
    root = args.out / name
    example = ROOT / 'examples' / f'{name}.md'
    if not (root / 'game.json').exists():
        invoke(args.exe, 'create', example, root, '--offline', '--no-capture', '--no-package')
    elif (root / 'docs/game-design.md').read_text('utf-8-sig') != example.read_text('utf-8-sig'):
        raise ValueError(f'{root} contains a different design. Choose a new --out.')
    print(f'{name}  |  {args.runs} trials', flush=True)
    result = invoke(args.exe, 'autoplay', root, '--seed', args.seed, '--runs', args.runs, '--shots', args.shots)
    report = Path(result['report'])
    folder = report.parent
    data = json.loads((folder / 'report.json').read_text('utf-8'))
    if not data['search']['won'] or data['search']['source'] != 'search':
        raise ValueError(f'AI did not solve {name} within its budget')
    if data['confirmed'] != len(data['failures']) or not data['regression']:
        raise ValueError(f'Unconfirmed evidence or failed regressions in {report}')
    if args.shots and data['failures'] and not data['screenshots']:
        raise ValueError(f'No GPU evidence in {report} {data["warnings"]}')
    solution = json.loads((folder / 'solution.json').read_text('utf-8'))
    request = folder / 'verify-solution.json'
    request.write_text(json.dumps({'revision': data['revision'], 'replay': solution}), encoding='utf-8')
    verified = invoke(args.exe, 'call', root, 'run_playtest', '@' + str(request))
    if verified['revision'] != data['revision'] or verified['result']['phase'] != 'won':
        raise ValueError('project changed or solution did not win during verification')
    sample = next((f for f in data['failures'] if f['image']), data['first_failure'])
    if sample:
        reproduced = invoke(args.exe, 'reproduce', root, data['run_id'], sample['index'], '--no-capture')
        if not reproduced['confirmed']:
            raise ValueError('failure replay differs')
        (folder / 'verified-replay.json').write_text(json.dumps(reproduced, ensure_ascii=False, indent=2), encoding='utf-8')
    print(f"{name}  |  {data['search']['ticks']} ticks  |  {data['summary']['rate']}%  |  "
          f"{data['confirmed']} reproduced  |  {data['screenshots']} frames  |  {report}", flush=True)
    return data


def dashboard(args, reports):
    def link(path):
        return quote(path.relative_to(args.out).as_posix())
    cards = []
    for i, item in enumerate(reports, 1):
        path = Path(item['report'])
        preview = next((x['image'] for x in item['failures'] if x['image']), None)
        art = f'<img alt="실패 재현 화면" src="{link(path.parent / preview)}">' if preview else ''
        summary = item['summary']
        fix = item['fix']
        def changes(key):
            return f"{summary[key]} → {fix['summary'][key]}곳" if fix else f"{summary[key]}곳"
        target = f"{fix['summary']['rate']:.1f}%" if fix else '없음'
        status = ('후보 검증 통과' if fix['accepted'] else '수정 보류') if fix else '후보 없음'
        cards.append(f"""<article><div class="art">{art}<b>0{i} / {EXAMPLES[i-1].upper()}</b></div>
        <div class="info"><h2>{escape(item['title'])}</h2>
        <div class="route">탐색 성공 · {item['search']['ticks']}틱 · 입력 {item['runs']:,}회</div>
        <p>변형 입력 통과율 <span>수정 후보</span></p>
        <div class="numbers">{summary['rate']:.1f}%<small> → </small><em>{target}</em></div>
        <div class="bar"><div style="width:{summary['rate']}%"></div></div>
        <p>재현 확인 <span>{item['confirmed']:,} / {summary['failed']:,}</span></p>
        <p>입력 여유 부족 <span>{changes('tight')}</span></p>
        <p>진행 정체 의심 <span>{changes('blocked')}</span></p>
        <p>경계 이탈 <span>{changes('out_of_bounds')}</span></p>
        <p>수정 상태 <span>{status}</span></p>
        <a href="{link(path)}">상세 리포트 열기　↗</a></div></article>""")
    page = f"""<!doctype html><html lang="ko"><meta charset="utf-8">
    <meta name="viewport" content="width=device-width,initial-scale=1">
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; style-src 'unsafe-inline'">
    <title>REngine AutoPlay · 예제 검증</title><style>
    *{{box-sizing:border-box}}body{{margin:0;background:#0c141f;color:#f4f7ff;font:16px 'Malgun Gothic',sans-serif}}
    main{{max-width:1280px;margin:auto;padding:3vh 4vw}}header{{color:#79ebc4;letter-spacing:3px;font-weight:bold}}
    h1{{margin:14px 0;font-size:clamp(26px,3vw,44px)}}section{{display:grid;grid-template-columns:repeat(auto-fit,minmax(275px,1fr));gap:18px;margin:34px 0 26px}}
    article{{background:#142235;border:1px solid #2a4059;border-radius:16px;overflow:hidden}}.info{{padding:22px}}
    .art{{position:relative;background:#0c1827;aspect-ratio:16/9}}img{{display:block;width:100%}}b{{position:absolute;top:14px;left:14px;padding:6px 12px;color:#91f8d3;background:#071322ee;border-radius:7px;font:13px monospace}}
    .route,p,footer,aside{{color:#b2c5db;font-size:14px;line-height:1.6}}h2{{margin:0 0 5px}}.route{{margin-bottom:20px}}p{{margin:8px 0}}span{{float:right;color:white}}
    .numbers{{font-size:30px;font-weight:bold}}em{{color:#80f4cd;font-style:normal;float:right}}small{{color:#8297b0;margin-left:4px}}
    .bar{{background:#24394f;height:5px;border-radius:3px;margin:13px 0 20px}}.bar div{{height:100%;background:#62c2ff;border-radius:3px}}
    a{{display:block;text-align:center;background:#7be8c4;color:#092734;padding:13px;border-radius:8px;text-decoration:none;margin-top:24px;font-weight:bold}}a:hover{{background:#b2ffe3}}
    </style><main><header>RENGINE　/　AUTOPLAY</header>
    <h1>예제 게임 자동 테스트</h1>
    <aside>게임 {len(reports)}개　·　총 {sum(r['runs'] for r in reports):,}회　·　실패 재현 {sum(r['confirmed'] for r in reports):,}건　·　시드 {args.seed}</aside>
    <section>{''.join(cards)}</section>
    <footer>상단 이미지는 각 게임의 실제 실패 재현 화면입니다. 통과율은 탐색용 입력을 제외하고 계산했습니다.<br>
    일반 패배와 입력 종료도 재현 대상에 포함됩니다. 수정 후보는 같은 입력으로 검사했으며 원본 프로젝트에는 적용하지 않았습니다.</footer></main></html>"""
    path = args.out / 'index.html'
    if path.exists():
        path = args.out / f"index-{datetime.now():%Y%m%d-%H%M%S}.html"
    with path.open('x', encoding='utf-8') as file:
        file.write(page)
    print(path, flush=True)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--exe', type=Path, default=ROOT / 'target/release/rengine.exe')
    parser.add_argument('--out', type=Path, default=ROOT / 'Projects/AutoPlay')
    parser.add_argument('--runs', type=int, default=1000)
    parser.add_argument('--shots', type=int, default=3)
    parser.add_argument('--seed', type=int, default=42)
    options = parser.parse_args()
    options.exe = options.exe.resolve(strict=True)
    options.out = options.out.resolve()
    if sys.stdout.encoding.lower() != 'utf-8':
        sys.stdout.reconfigure(encoding='utf-8')
    dashboard(options, [test(options, name) for name in EXAMPLES])
