# clicks through an update of the installed app to a pretended 99.0.0, which it gets from here
import glob, hashlib, http.server, json, os, plistlib, subprocess, sys, threading, time
APP = '/Applications/Excalidraw RS.app'; EXE = APP + '/Contents/MacOS/excalidraw-rs'; OUT = os.path.abspath('logs'); os.makedirs(OUT, exist_ok=True)
new = glob.glob('new/*.dmg')[0]; data = open(new, 'rb').read(); fetched = []
release = dict(tag_name='v99.0.0', html_url='https://github.com/Venom-a/excalidraw-rs/releases', assets=[dict(name=os.path.basename(new), size=len(data), digest='sha256:' + hashlib.sha256(data).hexdigest(), browser_download_url='http://127.0.0.1:8123/file')])
class Server(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        fetched.append(self.path); body = data if self.path == '/file' else json.dumps(release).encode()
        self.send_response(200); self.send_header('content-length', str(len(body))); self.end_headers(); self.wfile.write(body)
    def log_message(self, *a): pass
threading.Thread(target=http.server.ThreadingHTTPServer(('127.0.0.1', 8123), Server).serve_forever, daemon=True).start()
def out(*a, t=60):
    r = subprocess.run(a, capture_output=True, text=True, timeout=t); return (r.stdout + r.stderr).strip()
def pids(): return subprocess.run(['pgrep', '-f', '/excalidraw-rs$'], capture_output=True, text=True).stdout.split()
def shot(name): subprocess.run(['screencapture', '-x', f'{OUT}/{name}.png'], timeout=30)
def version(): return plistlib.load(open(APP + '/Contents/Info.plist', 'rb'))['CFBundleVersion']
def said(): # by the program in its place
    ask = json.dumps(dict(jsonrpc='2.0', id=1, method='initialize', params=dict(protocolVersion='2025-06-18', capabilities={}, clientInfo=dict(name='t', version='1'))))
    return json.loads(subprocess.run([EXE, '--mcp'], input=ask + '\n', capture_output=True, text=True, timeout=60).stdout)['result']['serverInfo']['version']
JS = '''function run(a) {
  const p = Application('System Events').processes.whose({ bundleIdentifier: 'io.github.excalidraw-rs' })[0]; p.frontmost = true;
  const seen = [];
  for (const e of p.windows[0].entireContents()) {
    const t = []; for (const k of ['title', 'description', 'value', 'name']) { try { const v = e[k](); if (v) t.push(String(v)); } catch (_) {} }
    seen.push(t[0]); if (t.some(x => x === a[0])) { if (a[1]) { const [x, y] = e.position(), [w, h] = e.size(); return Math.round(x + w / 2) + ' ' + Math.round(y + h / 2); } e.actions.byName('AXPress').perform(); return 'pressed'; } }
  return 'none: ' + seen.filter(x => x).join(' | ');
}'''
def press(label, seconds=40):
    end = time.time() + seconds
    while True:
        r = out('osascript', '-l', 'JavaScript', '-e', JS, label)
        if r == 'pressed': print('pressed', label, flush=True); return time.sleep(1.5)
        if time.time() > end: shot('stuck'); sys.exit(f'no {label}: {r[:1500]}')
        time.sleep(1)
print('before', version(), said(), 'Gatekeeper:', out('spctl', '--status'), flush=True); assert version() != '99.0.0'
# as if a browser had downloaded it, and the user allowed it
mark = f'00c3;{int(time.time()):x};Safari;'; print(out('xattr', '-r', '-w', 'com.apple.quarantine', mark, APP))
drawing = os.path.expanduser('~/Documents/mine.excalidraw'); os.makedirs(os.path.dirname(drawing), exist_ok=True)
json.dump(dict(type='excalidraw', version=2, elements=[]), open(drawing, 'w'))
print(out('open', '-a', APP, drawing)); time.sleep(8); first = pids(); print('app', first, flush=True); shot('1-open'); assert len(first) == 1
r = out('osascript', '-e', 'tell application "System Events" to keystroke "," using command down'); print('keys:', r or 'fine'); time.sleep(2); shot('2-preferences')
press('Updates'); shot('3-updates')
press('Update'); press('Restart now', 90) if len(sys.argv) < 2 else None
end = time.time() + 40
while time.time() < end and (pids() == first or len(pids()) != 1): time.sleep(.5)
time.sleep(6); shot('4-after'); now = pids()
print('after', version(), said(), 'app', now, 'fetched', fetched, flush=True)
print('marks:', out('xattr', '-l', APP) or 'none', '| neighbours:', [n for n in os.listdir('/Applications') if 'xcalidraw' in n])
print('signature:', out('codesign', '--verify', '--deep', '--strict', APP) or 'fine', '| images:', out('hdiutil', 'info').count('image-path'))
settings = glob.glob(os.path.expanduser('~/Library/Application Support/*xcalidraw*/settings.json')); print(settings)
title = out('osascript', '-e', 'tell application "System Events" to get name of window 1 of (first process whose bundle identifier is "io.github.excalidraw-rs")'); print('window:', title)
assert version() == said() == '99.0.0' and len(now) == 1 and now != first, 'not updated'
assert 'mine' in title, 'the drawing is not open again'
assert [n for n in os.listdir('/Applications') if 'xcalidraw' in n] == ['Excalidraw RS.app'], 'something is left'
press_after = out('osascript', '-e', 'tell application "Excalidraw RS" to quit'); time.sleep(4); print('ended by itself:', not pids())
