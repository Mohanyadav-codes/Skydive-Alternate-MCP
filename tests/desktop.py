"""Integration checks on a new disposable Branch Lab. Do not move the mouse during input."""
import ctypes as ct
import json, subprocess, sys, time, threading, queue
from pathlib import Path

root=Path(__file__).resolve().parents[1]
app=Path(sys.argv[1]).resolve() if len(sys.argv)>1 else root/'Branch.exe'
worker=subprocess.Popen([app,'--uia-worker','0'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,encoding='utf8')
responses=queue.Queue()
def reader():
    for line in worker.stdout:
        responses.put(json.loads(line))
threading.Thread(target=reader,daemon=True).start()
u=ct.windll.user32
u.SetThreadDpiAwarenessContext(ct.c_void_p(-4))
def ask(op,fail=None,**args):
    worker.stdin.write(json.dumps(dict(op=op,**args))+'\n')
    worker.stdin.flush()
    r=responses.get(timeout=12)
    if fail:
        assert fail in r.get('error',''),r.get('error','expected rejection')
    else:
        assert 'data' in r,r.get('error')
    return r.get('data')
def find():
    return next((w for w in ask('windows') if w['pid']==lab and w['title']=='Branch Lab'),None)
def manage(action,**kw):
    u.AllowSetForegroundWindow(worker.pid)
    return ask('window',action=action,target=t,confirmed=True,**kw)
def scan():
    return ask('scan',hwnd=t['hwnd'],pid=lab)
def step(kind,**kw):return dict(kind=kind,**kw)
def control(s,name):
    return next(n['id'] for n in s['nodes'] if n['name']==name and n['actions'])
def sequence(s,*steps,fail=None):
    u.AllowSetForegroundWindow(worker.pid)
    result=ask('sequence',target=t,session=s['session'],steps=steps,confirmed=True,fail=fail)
    time.sleep(.14)
    return result
def check(label):
    s=scan()
    assert any(n['name']==label for n in s['nodes']),[n['name'] for n in s['nodes']]
lab=None
try:
    # Give the operator time to let go of the mouse after approving the test.
    last=(ct.c_uint32*2)(8,0)
    for _ in range(120):
        if u.GetLastInputInfo(ct.byref(last)) and (ct.windll.kernel32.GetTickCount()-last[1])%2**32>2200:break
        time.sleep(.15)
    else:raise RuntimeError('Desktop busy, test skipped')
    ask('launch',path='lab',confirmed=False,fail='Confirmation')
    lab=ask('launch',path='lab',confirmed=True)['pid']
    for _ in range(45):
        w=find()
        if w:break
        time.sleep(.12)
    assert w,'Lab not visible'
    t={k:w[k] for k in ('hwnd','pid','title')}
    assert any(p['pid']==lab and p['exe'].lower()=='branchlab.exe' for p in ask('processes'))
    ask('window',action='minimize',target=dict(t,pid=0),confirmed=True,fail='changed')
    time.sleep(.4)
    print('PASS launch, process discovery, stale target rejection')
    for action,state in [('minimize','minimized'),('restore','normal'),('maximize','maximized'),('restore','normal')]:
        result=manage(action)
        assert result['window']['state']==state,result
    size={'x':48,'y':40,'width':max(w['width']+40,500),'height':max(w['height']+20,555)}
    pos=manage('bounds',bounds=size)
    assert pos['verified'] and all(abs(pos['window'][k]-v)<=2 for k,v in size.items()),pos
    assert manage('focus')['window']['active']
    print('PASS minimize, restore, maximize, move/resize and focus')
    s=scan()
    secret=next(n['id'] for n in s['nodes'] if n.get('protected'))
    sequence(s,step('focus',id=secret),fail='protected')
    sequence(s,step('wait',ms=10),fail='Scan')
    sequence(scan(),step('key',keys='Alt+F4'),fail='window panel')
    sequence(scan(),step('click',x=-3,y=1),fail='outside')
    print('PASS protected controls, stale session, invalid shortcut and bad coordinates')
    s=scan()
    sequence(s,step('focus',id=control(s,'Note')),step('type',text='Initial'),step('key',keys='Ctrl+A'),step('type',text='Mohan 42'),step('hold',keys='Shift',ms=70),step('wait',ms=100))
    assert u.GetAsyncKeyState(16)>=0
    def get_note():
        h=0
        for i in range(30):
            h=u.FindWindowExW(t['hwnd'],h,None,None)
            if not h:break
            cls=ct.create_unicode_buffer(128)
            u.GetClassNameW(h,cls,len(cls))
            if 'EDIT' in cls.value.upper() and not u.GetWindowLongW(h,-16)&32:
                buf=ct.create_unicode_buffer(80)
                u.SendMessageW(h,13,len(buf),buf)
                if buf.value:return buf.value
    assert get_note()=='Mohan 42',get_note()
    print('PASS UIA focus, Unicode typing, shortcut, hold/release, wait')
    s=scan()
    sequence(s,step('element',id=control(s,'Add one')))
    check('Count 1')
    scale=w['clientWidth']/430
    xy=dict(x=int(82*scale),y=int(350*scale))
    sequence(scan(),step('move',**xy),step('click',**xy))
    check('Click')
    for kind,expect in [('right','Right click'),('double','Double click'),('drag','Dragged'),('scroll','Scrolled')]:
        time.sleep(.55)
        extra={'drag':dict(to_x=int(245*scale),to_y=int(365*scale)),'scroll':dict(ticks=-2)}.get(kind,{})
        sequence(scan(),step(kind,**xy,**extra))
        check(expect)
        print('PASS',kind)
    print('PASS UIA click, pointer move, left click')
    s=scan()
    threading.Timer(.55,lambda: (worker.stdin.write('STOP\n'),worker.stdin.flush())).start()
    sequence(s,step('hold',keys='Shift',ms=2200),step('type',text='Skipped'),fail='Stopped')
    assert u.GetAsyncKeyState(16)>=0 and get_note()=='Mohan 42'
    print('PASS stop cancels remaining steps and releases Shift')
    worker.wait(timeout=5)
    worker=subprocess.Popen([app,'--uia-worker','0'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,encoding='utf8')
    threading.Thread(target=reader,daemon=True).start()
    assert manage('close')['closed']
    print('PASS graceful close')
finally:
    if lab and 't' in globals():
        own=ct.c_ulong()
        u.GetWindowThreadProcessId(t['hwnd'],ct.byref(own))
        if own.value==lab:u.PostMessageW(t['hwnd'],16,0,0)
    if worker.poll() is None:worker.terminate()
    worker.wait(timeout=4)
