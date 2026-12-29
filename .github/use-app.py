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
do('new_drawing'); end = time.time() + float(sys.argv[1]); rounds = 0; slowest = 0; kinds = ['rectangle', 'ellipse', 'diamond', 'sticky_note']
while time.time() < end:
    t = time.time(); k = rounds % 40
    if k == 0 and rounds: do('delete_elements', ids=[e['id'] for e in do('get_drawing')['elements']])
    x, y = (k % 8) * 260, (k // 8) * 200
    do('add_elements', elements=[dict(type=kinds[k % 4], id=f'b{rounds}', x=x, y=y, width=180, height=110, text=f'Box {k} 你好 مرحبا 😀', background_color='#a5d8ff', fill_style=['solid', 'hachure'][k % 2])])
    if k % 8: do('add_elements', elements=[{'type': 'arrow', 'id': f'a{rounds}', 'from': f'b{rounds - 1}', 'to': f'b{rounds}', 'text': 'to'}])
    do('update_elements', elements=[dict(id=f'b{rounds}', width=200, stroke_color='#e03131')])
    if k % 10 == 9:
        for f in ('pdf', 'png', 'svg', 'pptx'): do('export_drawing', path=f'{OUT}/drawing.{f}', overwrite=True)
        do('view_drawing'); do('undo')
    if k == 39: shot(f'window-{rounds}')
    slowest = max(slowest, time.time() - t); rounds += 1
    if rounds % 20 == 0:
        rss = subprocess.run(['ps', '-o', 'rss=', '-p', app()[0]], capture_output=True, text=True).stdout.strip()
        print(f'{rounds} rounds, slowest {slowest:.2f}s, {int(rss) // 1024} MB', flush=True)
    time.sleep(.05)
f = f'{OUT}/saved.excalidraw'; do('save_drawing', path=f); d = json.load(open(f)); print('saved', len(d['elements']))
shot('window-end'); assert app() == pid, 'it ended'; print('sizes', {f: os.path.getsize(f'{OUT}/drawing.{f}') for f in ('pdf', 'png', 'svg', 'pptx')})
subprocess.run(['osascript', '-e', 'tell application "Excalidraw RS" to quit'], timeout=30); time.sleep(4); print('ended by itself:', not app())
