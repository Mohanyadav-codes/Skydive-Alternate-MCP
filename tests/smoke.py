"""Run with Python 3 on Windows. Only interact with the lab process we launch."""
import json, subprocess, time, sys, queue, threading
from pathlib import Path

root = Path(__file__).resolve().parents[1]
binary = Path(sys.argv[1]).resolve() if len(sys.argv)>1 else root / "Branch.exe"
lab = subprocess.Popen([str(root/"BranchLab.exe")])
q=queue.Queue()
worker=None
def read_lines():
    for line in worker.stdout:
        q.put(line)
    q.put(None)

def call(op, fail=False, **kw):
    worker.stdin.write(json.dumps(dict(op=op, **kw))+"\n")
    worker.stdin.flush()
    line=q.get(timeout=15)
    assert line is not None, "Worker disconnected"
    reply=json.loads(line)
    assert ("error" in reply)==fail,reply.get("error","Expected refusal")
    return reply.get("data")

def scan():
    result=call("scan",**target)
    serialized=json.dumps(result)
    assert "HiddenTestName" not in serialized and "DummySecret42" not in serialized
    assert any(n.get("protected") and not n["actions"] for n in result["nodes"])
    return result

def action(s,act,name,confirm=True,fail=False):
    node=next((n for n in s["nodes"] if act in n["actions"] and n["name"]==name),None)
    assert node, [(n["name"],n["role"],n["actions"]) for n in s["nodes"]]
    return call("act",fail=fail,session=s["session"],id=node["id"],action=act,confirmed=confirm,text="Hello Mohan")

try:
    worker=subprocess.Popen([str(binary),"--uia-worker","0"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,encoding="utf8")
    threading.Thread(target=read_lines,daemon=True).start()
    for _ in range(50):
        match=next((w for w in call("windows") if w["pid"]==lab.pid and w["title"]=="Branch Lab"),None)
        if match: break
        time.sleep(.15)
    assert match,"Test window did not appear on this desktop"
    target=dict(hwnd=match["hwnd"],pid=lab.pid)
    time.sleep(.5)
    call("scan",hwnd=match["hwnd"],pid=0,fail=True)
    s=scan()
    print("PASS target validation and password masking;",len(s["nodes"]),"controls;",s["ms"],"ms")
    action(s,"toggle","Pin note",False,True)
    s=scan()
    assert action(s,"toggle","Pin note")["verified"]
    action(s,"toggle","Pin note",fail=True)
    print("PASS confirmation, toggle and stale session rejection")
    assert action(scan(),"set","Note")["verified"]
    print("PASS replace text and verify")
    action(scan(),"invoke","Add one")
    time.sleep(.35)
    assert any(n["name"]=="Count 1" for n in scan()["nodes"])
    print("PASS invoke verified by next scan")
    call("clear")
finally:
    for child in (worker,lab):
        if child is not None:
            child.terminate()
            child.wait(timeout=5)
