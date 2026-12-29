# draws in the installed app as an AI app does, for some minutes, and saves and exports what's drawn
import base64, json, os, subprocess, sys, time
APP = '/Applications/Excalidraw RS.app'; EXE = os.environ.get('EXE') or APP + '/Contents/MacOS/excalidraw-rs'; OUT = os.path.abspath('logs'); os.makedirs(OUT, exist_ok=True)
subprocess.run(['open', APP], check=True) if os.path.exists(APP) else subprocess.Popen([EXE]); time.sleep(8)
p = subprocess.Popen([EXE, '--mcp'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding='utf8'); n = 0
def ask(method, params):
    global n; n += 1
    p.stdin.write(json.dumps(dict(jsonrpc='2.0', id=n, method=method, params=params)) + '\n'); p.stdin.flush()
    return json.loads(p.stdout.readline())['result']
def do(name, **a):
    r = ask('tools/call', dict(name=name, arguments=a)); c = r['content'][0]
    if r.get('isError'): raise Exception(f"{name}: {c['text']}")
    return base64.b64decode(c['data']) if c['type'] == 'image' else json.loads(c['text'])
ask('initialize', dict(protocolVersion='2025-06-18', capabilities={}, clientInfo=dict(name='test', version='1')))
def app(): return subprocess.run(['pgrep', '-f', 'MacOS/excalidraw-rs$'], capture_output=True, text=True).stdout.split()
def shot(name): subprocess.run(['screencapture', '-x', f'{OUT}/{name}.png'], timeout=30)
pid = app(); print('app', pid, flush=True); assert pid
many = int(sys.argv[1]); MIXED = len(sys.argv) > 2; els = []
for i in range(many):
    els.append(dict(type=['rectangle', 'ellipse', 'diamond'][i % 3], id=f'e{i}', x=i % 60 * 130, y=i // 60 * 110, width=10 + i * 37 % 400 if MIXED else 100, height=10 + i * 53 % 300 if MIXED else 80, backgroundColor='#a5d8ff', fillStyle='hachure',
        strokeColor='#1e1e1e', strokeWidth=2, strokeStyle='solid', roughness=1, opacity=100, angle=0, seed=i + 1, version=1, versionNonce=1, isDeleted=False, groupIds=[], frameId=None,
        roundness=None, boundElements=[], updated=1, link=None, locked=False))
f = f'{OUT}/big.excalidraw'; json.dump(dict(type='excalidraw', version=2, source='test', elements=els, appState={}, files={}), open(f, 'w'))
t = time.time(); do('open_drawing', path=f); print(f'opened after {time.time() - t:.2f}s', flush=True); time.sleep(3); shot('opened')
times = []; end = time.time() + 45
while time.time() < end:
    t = time.time(); do('update_elements', elements=[dict(id=f'e{len(times) % many}', background_color='#ffc9c9')]); times.append(time.time() - t); time.sleep(.05)
rss = subprocess.run(['ps', '-o', 'rss=', '-p', app()[0]], capture_output=True, text=True).stdout.strip()
print(f'{len(times)} changes, {sum(times) / len(times):.3f}s each, slowest {max(times):.2f}s, {int(rss or 0) // 1024} MB', flush=True)
shot('end'); assert app() == pid, 'it ended'
