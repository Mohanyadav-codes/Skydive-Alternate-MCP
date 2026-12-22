"""Exercise the packaged server over real stdio using a temporary lab.
No AI provider calls. The test drives only its own Branch review window via UIA.
Explicit --chrome-spotify instead opens a real Google search in Chrome and leaves it open.
"""
from pathlib import Path
import json, queue, subprocess, sys, threading, time
app=Path(sys.argv[1]).resolve() if len(sys.argv)>1 else Path(__file__).resolve().parents[1]/'Branch.exe'
tools={'branch_windows','branch_launch','branch_act','branch_sequence','branch_scan','branch_window','branch_listen','branch_reply','branch_apps'}
def run(*args):
    return subprocess.Popen([app,*args],stdin=subprocess.PIPE,stdout=subprocess.PIPE,encoding='utf8')
class Client:
    def __init__(self,modern=False,voice_turn=False):
        self.p=run('--mcp','--voice-turn') if voice_turn else run('--mcp')
        self.q=queue.Queue()
        self.i=0
        self.modern=modern
        def read():
            for line in self.p.stdout:
                self.q.put(json.loads(line))
            self.q.put(None)
        threading.Thread(target=read,daemon=True).start()
    def send(self,method,params,notification=False):
        msg={'method':method,'params':params,'jsonrpc':'2.0'}
        if not notification:
            self.i+=1
            msg['id']=self.i
            if self.modern:
                params['_meta']={'io.modelcontextprotocol/protocolVersion':'2026-07-28','io.modelcontextprotocol/clientCapabilities':{},'io.modelcontextprotocol/clientInfo':{'name':'branch-test','version':'1.0'}}
        self.p.stdin.write(json.dumps(msg)+'\n');self.p.stdin.flush()
        return self.i
    def recv(self,n):
        while True:
            r=self.q.get(timeout=18)
            assert r is not None,'Unexpected EOF'
            if 'id' not in r:continue
            if r['id']==n:return r
    def startup(self):
        if self.modern:
            r=self.recv(self.send('server/discover',{}))
            assert 'result' in r,r
        else:
            r=self.recv(self.send('initialize',{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'branch-test','version':'1.0'}}))
            assert r['result']['serverInfo']['name']=='branch',r
            self.send('notifications/initialized',{},True)
        r=self.recv(self.send('tools/list',{}))
        assert {x['name'] for x in r['result']['tools']}==tools,r
    def request(self,name,**kw):
        return self.send('tools/call',{'name':'branch_'+name,'arguments':kw})
    def result(self,n,err=None):
        r=self.recv(n)
        assert 'result' in r,r
        v=r['result']
        if err:
            assert v['isError'] and err in v['structuredContent']['error'],r
        else:assert not v.get('isError'),r
        return v['structuredContent']
    def close(self):
        if self.p.poll() is None:
            self.p.stdin.close()
            try:self.p.wait(timeout=8)
            except subprocess.TimeoutExpired:
                self.p.terminate()
                raise AssertionError('Server failed to stop on EOF')
ui=run('--uia-worker','0')
def worker(op,**kw):
    ui.stdin.write(json.dumps(dict(op=op,**kw))+'\n');ui.stdin.flush()
    r=json.loads(ui.stdout.readline())
    assert 'data' in r,r.get('error')
    return r['data']
def button(label,expected=None,pointer=False):
    # Only this disposable test process. Never click in an existing session.
    for _ in range(45):
        windows=worker('windows')
        w=next((w for w in windows if w['pid']==host.p.pid),None)
        if w:
            if w['state']=='minimized':
                worker('window',target={k:w[k] for k in ['hwnd','pid','title']},action='restore',confirmed=True)
                time.sleep(.3)
                continue
            s=worker('scan',hwnd=w['hwnd'],pid=w['pid'])
            names=[n['name'] for n in s['nodes']]
            b=next((n for n in s['nodes'] if n['name']==label and 'invoke' in n['actions']),None)
            if b and (not expected or any(expected in v for v in names)):
                if pointer:
                    assert label=='Approve once' and expected=='sequence'
                    assert 'wait' in json.dumps(names) and 'Branch Lab' in json.dumps(names)
                    worker('sequence',target={k:w[k] for k in ('hwnd','pid','title')},
                           steps=[dict(kind='element',id=b['id'])],session=s['session'],confirmed=True)
                else:
                    worker('act',action='invoke',id=b['id'],session=s['session'],confirmed=True)
                time.sleep(.4)
                return
        time.sleep(.14)
    raise AssertionError(('No matching test control',label,w.get('state') if w else 'gone',
        [x for x in names if x in ('Approve once','Deny','No pending action','Nothing shared','Desktop access') or 'BUSY' in x] if w else []))
def scan():
    # Reconnecting UIA after cancelling the worker can temporarily return
    # just the window frame. Retry reads only, never a control invocation.
    for attempt in range(5):
        s=host.result(host.request('scan',target=target))
        assert all(x not in json.dumps(s) for x in ['DummySecret42','HiddenTestName','"hwnd"','"pid"','"session"','"key"'])
        if any(n.get('label')=='Add one' for n in s['nodes']):break
        time.sleep(.25)
    return s
def press(s):
    item=next(n for n in s['nodes'] if n.get('label')=='Add one')
    return host.request('act',node=item['node'],snapshot=s['snapshot'],target=target,action='invoke')
def count(s,v):
    observed=[n.get('label') for n in s['nodes'] if n.get('label','').startswith('Count ')]
    assert 'Count '+str(v) in observed,(len(s['nodes']),s['partial'],observed)
host=Client()
lab=None
try:
    host.startup()
    assert host.result(host.request('windows'))=={'windows':[]}
    for bad in [{'app_id':'notepad'},{'app_id':'lab','confirmed':True},
                {'app_id':'lab','query':'test'},{'app_id':'chrome','query':' '},
                {'app_id':'chrome','query':'a'*257},{'app_id':'chrome','query':'a\nb'},
                {'app_id':'chrome','args':['--test']},{'app_id':'chrome','url':'file://local'}]:
        r=host.recv(host.request('launch',**bad))
        assert 'error' in r or r['result']['isError'],r
    host.result(host.request('apps'),'DESKTOP_ACCESS_REQUIRED')
    host.result(host.request('launch',app_id='notepad'),'DESKTOP_ACCESS_REQUIRED')
    print('PASS initialize, nine tools, no default sharing, strict launch schema')
    if '--desktop' in sys.argv:
        # No provider. Only interact with the two disposable labs launched here.
        button('Desktop access')
        button('Allow desktop control')
        fixtures=[]
        try:
            assert isinstance(host.result(host.request('apps'))['apps'],list)
            host.result(host.request('launch',app_id='installed',shortcut='f'*32),'INVALID_SHORTCUT')
            for _ in range(2):
                fixtures.append(host.result(host.request('launch',app_id='lab'))['target'])
            overview=host.result(host.request('windows'))
            assert overview['mode']=='desktop'
            available={w['target'] for w in overview['windows'] if w['app'].lower()=='branchlab.exe'}
            assert set(fixtures)<=available and len(set(fixtures))==2
            assert all(w['app'].lower()!='branch.exe' for w in overview['windows'])
            for target in fixtures:
                s=scan();count(s,0)
                assert host.result(press(s))['status']=='dispatched'
                host.result(press(s),'STALE')
            for target in fixtures:
                count(scan(),1)
            print('PASS one grant, app discovery, independent writes and verification across two lab windows, no per-action review')
            other=Client(True)
            try:
                other.startup()
                assert other.result(other.request('windows'))=={'windows':[]}
                other.result(other.request('apps'),'DESKTOP_ACCESS_REQUIRED')
            finally:other.close()
        finally:
            for target in fixtures:
                host.result(host.request('window',target=target,action='close'))
            button('Revoke access')
        assert host.result(host.request('windows'))=={'windows':[]}
        host.result(host.request('apps'),'DESKTOP_ACCESS_REQUIRED')
        host.result(host.request('scan',target=fixtures[0]),'NO_SHARE')
        print('PASS session isolation, revocation and no residual desktop access')
        sys.exit(0)
    if '--chrome-spotify' in sys.argv:
        n=host.request('launch',app_id='chrome',query='Spotify & music')
        button('Deny','https://www.google.com/search?q=Spotify+%26+music')
        host.result(n,'DENIED')
        print('PASS encoded query and denial')
        prior={w['hwnd'] for w in worker('windows')}
        n=host.request('launch',app_id='chrome',query='Spotify')
        button('Approve once','https://www.google.com/search?q=Spotify')
        result=host.result(n)
        assert result=={'status':'dispatched','app':'chrome','shared':False,'page_verified':False},result
        assert host.result(host.request('windows'))=={'windows':[]}
        print('PASS search dispatched and no Chrome share')
        for _ in range(70):
            if any(w['hwnd'] not in prior and w['exe'].lower()=='chrome.exe'
                   and 'spotify' in w['title'].lower() and 'google' in w['title'].lower()
                   for w in worker('windows')):
                print('PASS new Chrome window title matches Spotify and Google')
                break
            time.sleep(.25)
        else:raise AssertionError('Search dispatched but page title not confirmed')
        sys.exit(0)
    if '--voice' in sys.argv:
        r=host.recv(host.request('listen',record=True))
        assert 'error' in r or r['result']['isError'],r
        host.result(host.request('reply',command_id='a'*32,text='Unsolicited'),'NO_MATCHING_COMMAND')
        pending=host.request('listen')
        button('Voice · Ready','Agent waiting for a command')
        button('Try sample')
        button('Send to agent')
        voice=host.result(pending)
        phrase=voice['transcript'].lower()
        assert 'branch lab' in phrase and 'add one' in phrase,phrase
        assert len(voice['command_id'])==32
        print('PASS local synthesis, Whisper and explicit MCP send:',phrase)
    prior={w['pid'] for w in worker('windows')}
    n=host.request('launch',app_id='lab')
    button('Approve once','Launch and share Branch Lab')
    target=host.result(n)['target']
    lab=next(w for w in worker('windows') if w['pid'] not in prior and w['title']=='Branch Lab' and w['exe'].lower()=='branchlab.exe')
    assert len(host.result(host.request('windows'))['windows'])==1
    s=scan();count(s,0)
    n=press(s)
    button('Deny','act')
    host.result(n,'DENIED')
    host.result(press(s),'STALE')
    print('PASS lab-only share, label filtering, local denial, stale ID rejection')
    s=scan();count(s,0)
    n=press(s)
    button('Approve once','act')
    assert host.result(n)['status']=='dispatched'
    host.result(press(s),'STALE')
    s=scan();count(s,1)
    print('PASS one approved click, verified Count 1, blocked replay')
    if '--voice' in sys.argv:
        reply=dict(command_id=voice['command_id'],text='Verified Count 1')
        assert host.result(host.request('reply',**reply))=={'delivered':True}
        host.result(host.request('reply',**reply),'NO_MATCHING_COMMAND')
        button('Voice · Reply')
        button('Done','Verified Count 1')
        print('PASS reply rendered, unsolicited and replayed replies refused')
    if '--input' in sys.argv:
        # A native input step must receive foreground access through the local approval.
        import ctypes
        u=ctypes.windll.user32
        last=(ctypes.c_uint32*2)(8,0)
        for _ in range(100):
            if u.GetLastInputInfo(ctypes.byref(last)) and (ctypes.windll.kernel32.GetTickCount()-last[1])%2**32>1800:break
            time.sleep(.1)
        else:raise RuntimeError('Desktop busy, optional input test skipped')
        s=scan()
        n=host.request('sequence',target=target,snapshot=s['snapshot'],steps=[{'kind':'wait','ms':50}])
        time.sleep(.45)
        u.AllowSetForegroundWindow(ui.pid if '--pointer' in sys.argv else host.p.pid)
        button('Approve once','sequence',pointer='--pointer' in sys.argv)
        assert host.result(n)['sent']==1
        print('PASS approved sequence')
    other=Client(True)
    try:
        other.startup()
        assert other.result(other.request('windows'))=={'windows':[]}
        other.result(other.request('launch',app_id='lab'),'BUSY')
    finally:other.close()
    print('PASS modern discovery, second-client isolation, lease and disconnect')
    n=press(s)
    time.sleep(.6)
    host.send('notifications/cancelled',{'requestId':n,'reason':'test'},True)
    time.sleep(.6)
    if host.result(host.request('windows'))['windows'][0]['state']=='minimized':
        n=host.request('window',target=target,action='restore')
        button('Approve once','window')
        assert host.result(n)['verified']
    s=scan();count(s,1)
    print('PASS client cancellation, no extra click')
    note=next(x['node'] for x in s['nodes'] if 'set' in x['actions'])
    n=host.request('act',target=target,snapshot=s['snapshot'],node=note,action='set',text='MCP lab check')
    button('Approve once','act')
    assert host.result(n)['verified']
    s=scan()
    assert 'MCP lab check' not in json.dumps(s)
    print('PASS approved text change and private value omitted')
    if '--expiry' in sys.argv:
        count(s,1)
        n=press(s)
        time.sleep(31)
        host.result(n,'EXPIRED')
        if host.result(host.request('windows'))['windows'][0]['state']=='minimized':
            n=host.request('window',target=target,action='restore')
            button('Approve once','window')
            assert host.result(n)['verified']
        s=scan();count(s,1)
        print('PASS approval expiration without another click')
        time.sleep(61)
        host.result(press(s),'STALE')
        print('PASS approval and snapshot expiration')
    n=host.request('window',target=target,action='restore')
    button('Deny','window')
    host.result(n,'DENIED')
    n=host.request('window',target=target,action='restore')
    button('Approve once','window')
    assert host.result(n)['verified']
    s=scan()
    node=next(n['node'] for n in s['nodes'] if 'set' in n['actions'])
    n=host.request('sequence',target=target,snapshot=s['snapshot'],steps=[{'kind':'focus','node':node},{'kind':'type','text':'Branch Lab'}])
    button('Deny','sequence')
    host.result(n,'DENIED')
    if '--voice' in sys.argv:
        n=host.request('listen')
        button('Revoke access','Agent waiting for a command')
        host.result(n,'CANCELLED')
        print('PASS revoke cancels listening')
    else:button('Revoke access')
    assert host.result(host.request('windows'))['windows']==[]
    host.result(host.request('scan',target=target),'NO_SHARE')
    print('PASS window/sequence review, revocation and post-revoke refusal')
    if '--voice' in sys.argv:
        host.close()
        host=Client(voice_turn=True)
        host.startup()
        n=host.request('windows')
        button('Revoke access','Select one window and choose Share window')
        host.result(n,'CANCELLED')
        print('PASS separate voice turn waits for explicit sharing and supports cancellation')
finally:
    if lab:
        worker('window',target={k:lab[k] for k in ['hwnd','pid','title']},action='close',confirmed=True)
    ui.terminate()
    host.close()
