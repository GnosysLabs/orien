"""Stage a separate native build. No files in the shipping wallet are modified."""
import json, shutil, sys
hot = '--hot' in sys.argv
from pathlib import Path
here = Path(__file__).resolve().parent
wallet = here.parents[1]
stage = wallet / 'target' / 'rays-offline-app'
stage.mkdir(parents=True,exist_ok=True)
for folder in ('ui','icons','capabilities'):
    if (stage/folder).exists():
        shutil.rmtree(stage/folder)
    shutil.copytree(wallet/folder,stage/folder)
(stage/'src').mkdir(exist_ok=True)
for name in ('Cargo.lock','build.rs','src/main.rs'):
    shutil.copyfile(wallet/name,stage/name)
shutil.copyfile(here/'host.rs',stage/'src/lib.rs')
shutil.copyfile(here/'live.rs',stage/'src/live.rs')
(stage/'src/ui-root.txt').write_text(str(wallet/'ui') if hot else '')
manifest = (wallet/'Cargo.toml').read_text().replace('../../crates/',str(wallet.parents[1]/'crates')+'/').replace('../../third_party/',str(wallet.parents[1]/'third_party')+'/')
(stage/'Cargo.toml').write_text(manifest)
config=json.loads((wallet/'tauri.conf.json').read_text())
config['identifier']='network.orien.rays.offline'
config['productName']='Orien Wallet Rays Offline'
if hot:
    config['identifier'] += '.dev'
    config['productName'] = 'Orien Wallet Rays Hot Reload'
config['app']['windows'][0].update(title='Orien Wallet · Offline',visible=True)
policy="default-src 'self'; connect-src 'self' ipc: http://ipc.localhost; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-src 'none'; form-action 'none'; object-src 'none'"
config['app']['security'].update(csp=policy,devCsp=policy)
config['bundle'].update(createUpdaterArtifacts=False,targets=['app'],macOS={'minimumSystemVersion':'11.0'})
config.pop('plugins',None)
(stage/'tauri.conf.json').write_text(json.dumps(config,indent=2))
page=(wallet/'ui/index.html').read_text()
rules=[]
def replace(old,new):
    global page
    assert page.count(old)==1,old
    rules.append((old,new))
    page=page.replace(old,new)
replace('</header>','''<div id="offline-left"><strong>OFFLINE</strong><select aria-label="Test account" id="offline-account"></select></div>
<div id="offline-right"><button id="offline-feed">Feed</button><button id="offline-chat">Chat</button><button id="offline-reset" title="Restore sample posts and clear local Rays">Reset</button></div>
</header><div id="offline-error" hidden></div>''')
replace('</style>', '''
  #offline-left,#offline-right { display:flex; align-items:center; gap:6px; position:absolute; -webkit-app-region:no-drag; }
  #offline-left { left:98px; } #offline-right { right:24px; }
  #offline-left strong { color:var(--good); letter-spacing:1px; font-size:10px; }
  #offline-left select,#offline-right button { background:var(--surface); color:var(--ink); border:1px solid var(--line); border-radius:20px; font:500 12px system-ui; padding:6px 10px; cursor:pointer; }
  #offline-right button:hover { background:var(--surface-hover); }
  #offline-error { color:var(--bad); }
  #status,#update,[data-tip],#ch-env,#ch-wheel,#cm-photo,#cm-gif,#rm-photo,#rm-gif { display:none!important; }
</style>''')
replace('  const invoke = (cmd, args) => {','''  const invoke = (cmd, args) => {
    if (cmd === "board_me") return invoke("market_call",{method:"GET",path:"/me",body:null}).then(({account,...rest})=>({...account,...rest}));
    if (cmd === "market_profile") return invoke("market_call",{method:"GET",path:"/profiles/"+args.id,body:null});
    if (cmd === "app_prefs") return Promise.resolve({});
    if (cmd === "notifications_muted") return Promise.resolve([]);
    if (cmd === "check_update") return Promise.resolve(null);
    if (cmd !== "market_call") return Promise.reject("Unavailable in the offline copy.");''')
replace('  async function home() {','''  async function home() { leaveRoom(); cm.pinned=null; return openCommunity(); }
  async function unusedLiveHome() {''')
replace('  loadBook().then(loadIcons).then(start).then(syncBook).catch((e) => { covered(false); problem("welcome-problem", e); });','')
replace('  invoke("board_me").then((me) => { board.me = me; if (me) { stepSwaps(); roomDot(); marketNews(); } }).catch(() => {});','')
replace('  setTimeout(ryLoad, 1500);',(here/'offline.js').read_text())
if hot:
    replace('<head>', '<head>\n<script>\n'+(here/'reload.js').read_text()+'\n</script>')
    replace('<strong>OFFLINE</strong>', '<strong id="hot-status" title="Watching apps/wallet/ui">OFFLINE · HOT</strong>')
    replace('    const cards = document.querySelectorAll', '    await window.restoreOfflineView();\n    const cards = document.querySelectorAll')
(stage/'src/rules.json').write_text(json.dumps(rules))
(stage/'ui/index.html').write_text(page.replace('localStorage', 'sessionStorage'))
print(stage)
