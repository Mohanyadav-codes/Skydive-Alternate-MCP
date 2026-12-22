"use strict";
const $ = id => document.getElementById(id);
const call = (name, args = {}) => window.__TAURI_INTERNALS__.invoke(name, args);
const rpc = req => call("request", {req});
const list = $("windows");
let snapshot=null, selected=-1, busy=false, generation=0, targets=[];
function tag(type,text,cls){
  const el=document.createElement(type);
  el.textContent=text;
  if(cls) el.className=cls;
  return el;
}
function status(message,error=false){
  $("status").textContent=message;
  $("status").classList.toggle("error",error);
}
function lock(on){
  busy=on;
  for(const id of ["windows","refresh","scan","search","details","windowPage","inputPage","treePage"]) $(id).inert=on;
  document.querySelector("nav").inert=on;
  $("scan").disabled=on||!list.value;
  $("refresh").disabled=on;
  $("scan").textContent=on?"Working…":"Scan tree";
  if(!on)window.updateDesktop?.();
}
function clear(){
  window.resetQueue?.();
  snapshot=null;selected=-1;
  $("search").value="";
  $("summary").textContent="";
  draw();inspect();
}
async function job(message, fn){
  if(busy)return;
  const gen=++generation;
  status(message);lock(true);
  try{
    const finish=await fn();
    if(generation===gen) finish();
  }catch(e){
    if(generation===gen){clear();status(String(e),true)}
  }finally{if(generation===gen)lock(false)}
}
function refresh(message="",preferPid=0){
  const old=list.value;
  clear();
  return job("Finding windows…",async()=>{
    await rpc({op:"clear"});
    const data=await rpc({op:"windows"});
    return ()=>{
      targets=data;
      list.replaceChildren(new Option("Choose an open window…",""));
      for(const item of data)list.add(new Option(item.title+"   ·   PID "+item.pid,String(item.hwnd)));
      if(data.some(w=>String(w.hwnd)===old))list.value=old;
      const match=data.find(w=>w.pid===preferPid);
      if(match)list.value=String(match.hwnd);
      status(message||data.length+" windows found. Scans run only on request.");
    }
  });
}
function draw(){
  const nodes=$("nodes");
  nodes.replaceChildren();
  $("count").textContent="";
  if(!snapshot){
    const e=tag("div","","empty");
    e.append(tag("div","Window\n├─ Edit field\n└─ Button","diagram"),tag("h3","Explore a window"),
      tag("p","Open Apps & windows to launch Branch Lab. Select a target above and scan its controls using Windows UI Automation."));
    nodes.append(e);return;
  }
  const term=$("search").value.toLowerCase().trim();
  let count=0;
  for(const n of snapshot.nodes){
    if(term&&![n.key,n.name,n.role].some(v=>v?.toLowerCase().includes(term)))continue;
    count++;
    const row=tag("button","","row");
    row.dataset.id=n.id;
    row.setAttribute("aria-pressed",n.id===selected);
    row.style.paddingLeft=(14+Math.min(n.depth,11)*13)+"px";
    const label=n.name||n.key||"Unnamed";
    row.title=label;
    row.append(tag("span",n.depth?"└":"◆","twig"),tag("span",label,"name"),tag("span",n.role||"control","role"));
    if(n.actions.length)row.append(tag("span","●","dot"));
    row.onclick=()=>{
      selected=n.id;
      for(const r of nodes.children)r.setAttribute("aria-pressed",r===row);
      inspect();
    };
    nodes.append(row);
  }
  if(!count)nodes.append(tag("p","No controls match this filter.","empty"));
  $("count").textContent=count+(snapshot.partial?" · partial":"");
}
const labels={invoke:"Press button",toggle:"Toggle",set:"Replace text",select:"Select item"};
function inspect(){
  const panel=$("details");
  panel.replaceChildren();
  const n=snapshot?.nodes[selected];
  if(!n){panel.append(tag("h3","No control selected"),tag("p","Choose a control to inspect its properties. A green dot marks controls with a supported action. Every change needs confirmation."));return}
  const info=tag("dl","");
  panel.append(tag("h3",n.name||"Unnamed control"),info);
  if(n.depth&&n.enabled&&!n.offscreen&&!n.protected){
    const b=tag("button","Queue this control");
    b.onclick=()=>window.queueControl(n.id);
    panel.append(b);
  }
  const details=[["Type",n.role],["Tree depth",String(n.depth)]];
  if(!n.protected){
    details.push(["Automation ID",n.key],["Enabled",n.enabled?"Yes":"No"],["Offscreen",n.offscreen?"Yes":"No"]);
    if(n.state!=null)details.push(["State",["Off","On","Mixed"][n.state]]);
  }
  for(const [key,val] of details)info.append(tag("dt",key),tag("dd",val||"–"));
  if(!n.actions.length){panel.append(tag("p",n.protected?"Protected field. Its name, value and children are omitted.":"Read only. No supported action is available here."));return}
  panel.append(tag("h2","Test an action"));
  for(const a of n.actions){
    const button=tag("button",labels[a]);
    const input=tag("textarea","");
    if(a==="set"){
      input.placeholder="New text for this field";
      input.maxLength=1024;input.spellcheck=false;
      input.setAttribute("aria-label","Replacement text");
      panel.append(input);
    }
    button.onclick=()=>confirmAction(n,a,input.value);
    panel.append(button);
  }
  panel.append(tag("p","Changes affect the selected app. Use the lab for your first test."));
}
function confirmAction(n,action,text){
  if(busy)return;
  if(action==="set"&&!text.trim()){status("Enter replacement text first.",true);return}
  const dialog=$("confirm");
  const req={op:"act",id:n.id,session:snapshot.session,confirmed:true,action,text};
  $("question").textContent=labels[action]+"?";
  $("summary").textContent=list.selectedOptions[0].text+" / "+(n.name||n.key||n.role)+" (#"+n.id+")"+(action==="set"?" → "+text:"");
  dialog.returnValue="";
  dialog.onclose=()=>{
    if(dialog.returnValue!=="ok")return;
    job("Running one action…",async()=>{
      const r=await rpc(req);
      return ()=>{
        clear();
        status((r.verified?"State change verified.":"Action dispatched. Check the result in the target window.")+" Scan again to continue.");
      }
    })
  };
  dialog.showModal();
}
$("scan").onclick=()=>{
  const w=targets.find(t=>String(t.hwnd)===list.value);
  if(!w)return;
  clear();
  job("Reading accessible controls…",async()=>{
    const s=await rpc({op:"scan",hwnd:w.hwnd,pid:w.pid});
    return ()=>{
      snapshot=s;selected=0;draw();inspect();$("nodes").scrollTop=0;
      status(s.nodes.length+" controls in "+s.ms+" ms."+(s.partial?" Scan limit reached. Showing part of the tree.":" Select a row to inspect it."));
    }
  })
};
$("stop").onclick=async()=>{
  generation++;lock(true);clear();list.replaceChildren();targets=[];window.clearDesktop?.();
  try{await call("stop");status("Worker stopped. Refresh to reconnect. Completed actions cannot be undone.")}
  catch(e){status(String(e),true)}finally{lock(false)}
};
$("refresh").onclick=refresh;
$("search").oninput=()=>{selected=-1;draw();inspect()};
list.onchange=()=>{
  clear();
  job("Selecting window…",async()=>{await rpc({op:"clear"});return ()=>status("Ready to scan the selected window.")})
};
// agent.js selects the inspector or MCP review surface on startup.
