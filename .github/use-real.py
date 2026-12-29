# the app that goes to users: it asks GitHub itself, and there's nothing newer
import os, subprocess, sys, time
sys.argv = ['x']; src = open('.github/use-update.py').read()
a, b = src.index('APP = '), src.index("new = glob.glob("); c, d = src.index('def out('), src.index("print('before'"); e, f = src.index('def preferences('), src.index('# as if a browser')
exec('import glob, json, plistlib\n' + src[a:b] + src[c:d] + src[e:f])
program = open(EXE, 'rb').read(); assert b'127.0.0.1:8123' not in program and b'api.github.com/repos/Venom-a/excalidraw-rs/releases/latest' in program, 'the wrong address'
print('version', version(), said()); subprocess.run(['open', APP]); time.sleep(8); preferences('real-1')
press('This is the newest version', 30, only_look=True); press('Check for updates'); press('This is the newest version', 30, only_look=True); shot('real-2'); quit()
