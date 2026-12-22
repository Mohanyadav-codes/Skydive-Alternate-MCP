"use strict";
const panels=["tree","window","input"];
const target=()=>targets.find(w=>String(w.hwnd)===list.value);
const ref=w=>({hwnd:w.hwnd,pid:w.pid,title:w.title});
const showName=w=>w.title+"   ·   "+w.exe+"   ·   PID "+w.pid;
let queue=[],processes=[],lastControl=null;
function tab(name){
  if(busy)return;
  for(const p of panels){
    $(p+"Page").hidden=p!==name;
    $(p+"Tab").setAttribute("aria-pressed",p===name);
  }
  updateDesktop();
  if(name==="window"&&!processes.length)loadProcesses();
}
panels.forEach(p=>$(p+"Tab").onclick=()=>tab(p));
function review(title,body,yes){
  const d=$("confirm");
  $("question").textContent=title;
  $("summary").textContent=body;
  d.returnValue="";
  d.onclose=()=>{if(d.returnValue==="ok")yes()};
  d.showModal();
}
function numberField(parent,id,label,value){
  const l=tag("label",label);
  const field=tag("input","");
  field.id=id;field.type="number";field.value=value;
  l.append(field);parent.append(l);
}
function numeric(id){
  const v=$(id).valueAsNumber;
  if(!Number.isSafeInteger(v))throw new Error("Enter whole numbers in all fields.");
  return v;
}
function windowDetails(){
  const w=target();
  $("windowTools").disabled=!w;
  $("bounds").replaceChildren();
  $("windowInfo").replaceChildren();
  if(!w){$("windowInfo").append(tag("p","Choose a window above, or launch an app below."));return}
  $("windowInfo").append(tag("h3",w.title),tag("p",w.exe+"  ·  PID "+w.pid+"  ·  "+w.state+"  ·  "+w.width+" × "+w.height+" px"+(w.active?"  ·  Active at refresh":"")));
  for(const k of ["x","y","width","height"])numberField($("bounds"),"dim"+k,k.toUpperCase(),w[k]);
}
function withRefresh(req){
  job("Waiting for Windows…",async()=>{
    const r=await rpc({...req,confirmed:true});
    if(req.op==="launch")await new Promise(resolve=>setTimeout(resolve,650));
    return ()=>{
      clear();processes=[];$("processes").replaceChildren();
      const result=req.op==="launch"?"Started PID "+r.pid+". If the app is still loading, refresh the list.":
        req.action==="close"?(r.closed?"Window closed.":"Close requested. Check for a save prompt.") :
        r.verified?"Window state verified.":"Windows adjusted the requested bounds. Check the actual size.";
      queueMicrotask(()=>refresh(result,r.pid));
    }
  });
}
for(const b of document.querySelectorAll("[data-action]")){
  b.onclick=()=>{
    const w=target();if(!w)return;
    const action=b.dataset.action,req={op:"window",action,target:ref(w)};
    let summary=showName(w);
    if(action==="bounds"){
      try{
        req.bounds=Object.fromEntries(["x","y","width","height"].map(k=>[k,numeric("dim"+k)]));
      }catch(e){status(e.message,true);return}
      summary+="\n"+JSON.stringify(req.bounds);
    }
    if(action==="close")summary+="\nWindows will ask the app to close. Save your work first.";
    review(b.textContent+"?",summary,()=>withRefresh(req));
  }
}
function launch(path){
  if(!path)return status("Enter the path of a local executable.",true);
  review("Launch application?",path+"\nOnly open applications you trust.",()=>withRefresh({op:"launch",path}));
}
$("lab").onclick=()=>launch("lab");
$("notepad").onclick=()=>launch("notepad");
$("launch").onclick=()=>launch($("path").value.trim().replace(/^"|"$/g,""));
function renderProcesses(){
  const term=$("filter").value.toLowerCase().trim();
  const box=$("processes");
  box.replaceChildren();
  for(const p of processes){
    if(!(p.exe+" "+p.pid).toLowerCase().includes(term))continue;
    const matches=targets.filter(w=>w.pid===p.pid);
    const b=tag("button",p.exe+"   ·   "+p.pid,"row");
    b.title=matches.length?"Choose the first visible window":"No listed window";
    b.disabled=!matches.length;
    b.onclick=()=>{list.value=String(matches[0].hwnd);list.onchange()};
    box.append(b)
  }
  if(!box.children.length)box.append(tag("p",processes.length?"No match.":"Reload to list processes."));
}
function loadProcesses(){
  job("Reading running apps…",async()=>{
    const data=await rpc({op:"processes"});
    return ()=>{
      processes=data.sort((a,b)=>a.exe.localeCompare(b.exe));
      renderProcesses();
      status("Running processes loaded. Select a process with a visible window.");
    }
  })
}
$("getApps").onclick=loadProcesses;
$("filter").oninput=renderProcesses;

const types={
  focus:"Focus control",element:"Click control",type:"Type text",key:"Press key or shortcut",
  hold:"Hold and release",move:"Move pointer",click:"Left click",right:"Right click",double:"Double click",
  scroll:"Scroll",drag:"Drag and drop",wait:"Wait"
};
for(const [key,name] of Object.entries(types))$("kind").add(new Option(name,key));
function args(){
  const kind=$("kind").value,box=$("args");
  box.replaceChildren();
  let tip="";
  if(["focus","element"].includes(kind)){
    const s=tag("select","");s.id="control";
    s.setAttribute("aria-label","Control");
    for(const n of snapshot?.nodes||[]){
      if(n.depth&&n.enabled&&!n.protected&&!n.offscreen)s.add(new Option("#"+n.id+" · "+n.role+" · "+(n.name||n.key||"Unnamed"),n.id));
    }
    if(lastControl!=null&&[...s.options].some(o=>+o.value===lastControl))s.value=String(lastControl);
    box.append(s);
    tip=kind==="focus"?"Focus an editable field before typing. Choose a field that accepts keyboard focus.":"Clicks the center of the live control. If another element covers it, the action stops.";
  }
  if(["move","click","right","double","scroll","drag"].includes(kind)){
    const group=tag("div","","fields");box.append(group);
    numberField(group,"x","X",50);numberField(group,"y","Y",50);
    if(kind==="drag"){numberField(group,"to_x","End X",130);numberField(group,"to_y","End Y",100)}
    if(kind==="scroll")numberField(group,"ticks","Ticks",-2);
    tip="Physical pixels from the top left inside the target window. Scroll ticks can be negative (down) or positive (up).";
  }
  if(kind==="type"||kind==="key"||kind==="hold"){
    const f=tag("input","");f.id="content";f.maxLength=kind==="type"?2048:40;
    f.placeholder=kind==="type"?"Text to type":kind==="hold"?"Shift":"Ctrl+A";
    f.setAttribute("aria-label",types[kind]);box.append(f);
    tip=kind==="type"?"Plain text only. Use separate steps for Enter and Tab. Never queue secrets.":"Use letters, numbers, arrows, Tab, Enter, F1–F12 (except F8), Ctrl, Shift and Alt.";
  }
  if(kind==="wait"||kind==="hold")numberField(box,"ms","Milliseconds (1–3000)",350);
  $("tip").textContent=tip;
}
$("kind").onchange=args;
function describeStep(step){
  const v=Object.entries(step).filter(([k])=>k!=="kind").map(([k,v])=>k+"="+v);
  if(step.id!=null)v.push(snapshot.nodes[step.id].name);
  return types[step.kind]+"   "+v.join("  ");
}
function drawQueue(){
  const info=$("queueInfo"),box=$("steps"),w=target();
  info.replaceChildren();box.replaceChildren();
  info.append(tag("h3",snapshot&&w?w.title:"Scan a window first"),tag("p",snapshot&&w?
    w.exe+"  ·  PID "+w.pid+"  ·  Client area "+w.clientWidth+" × "+w.clientHeight+" px":"Select a target and click Scan tree. A new scan clears pending steps."));
  queue.forEach((step,i)=>{
    const row=tag("div","","step");
    const remove=tag("button","Remove");
    remove.onclick=()=>{queue.splice(i,1);drawQueue()};
    row.append(tag("span",String(i+1),"small"),tag("div",describeStep(step)),remove);
    box.append(row);
  });
  $("run").disabled=!queue.length||!snapshot;
  $("append").disabled=!snapshot||queue.length>=24;
  $("empty").disabled=!queue.length;
}
$("append").onclick=()=>{
  try{
    const kind=$("kind").value,step={kind};
    for(const field of $("args").querySelectorAll("input,select")){
      if(!field.value)throw new Error("Choose a control or fill in the missing value.");
      if(field.id==="control"){step.id=Number(field.value);lastControl=step.id}
      else if(field.id==="content")step[kind==="type"?"text":"keys"]=field.value;
      else step[field.id]=numeric(field.id);
    }
    queue.push(step);drawQueue();
    status(queue.length+" of 24 steps queued. Review before running.");
  }catch(e){status(e.message,true)}
};
$("empty").onclick=()=>{queue=[];drawQueue()};
$("run").onclick=()=>{
  if(!snapshot||!queue.length)return;
  const req={op:"sequence",target:ref(target()),session:snapshot.session,steps:queue,confirmed:true};
  review("Run "+queue.length+" steps?",showName(target())+"\n"+queue.map((s,i)=>(i+1)+". "+describeStep(s)).join("\n"),()=>{
    job("Executing. Press F8 to stop.",async()=>{
      const r=await rpc(req);
      return ()=>{clear();status(r.sent+" steps sent in "+r.ms+" ms. Verify the outcome in the app and rescan.")}
    });
  });
};
window.queueControl=id=>{lastControl=id;$("kind").value="focus";tab("input")};
window.resetQueue=()=>{queue=[];lastControl=null;args();drawQueue()};
window.clearDesktop=()=>{processes=[];$("filter").value="";$("path").value="";renderProcesses()};
window.updateDesktop=()=>{windowDetails();drawQueue();args();renderProcesses()};
updateDesktop();
