"use strict";
// Only the local WebView can resolve a review. No browser or TCP service is exposed.
(async()=>{
  const state=await call("agent_status");
  if(!state.enabled){
    const exe="'"+state.exe.replaceAll("'","''")+"'";
    $("codex").value="codex mcp add branch -- "+exe+" --mcp";
    $("claude").value="claude mcp add --transport stdio branch -- "+exe+" --mcp";
    for(const field of [$("codex"),$("claude")])field.onclick=()=>field.select();
    $("mcpSetup").onclick=()=>$("setup").showModal();
    refresh();
    return;
  }
  document.title="Branch / MCP session "+state.pid;
  document.querySelector("nav").hidden=true;
  document.querySelector("main").hidden=true;
  $("mcpSetup").hidden=true;
  $("voiceOpen").hidden=state.voiceTurn;
  $("agent").hidden=false;
  $("stop").textContent="Revoke access";
  $("stop").title="Stop pending work and unshare";
  $("connection").textContent="MCP session  /  PID "+state.pid;
  let nonce=null,rows=[],stopped=false;
  const error=e=>{$("message").textContent=String(e);$("message").className="danger"};
  const select=$("agentTarget");
  const update=async()=>{
    try{
      rows=(await rpc({op:"windows"})).filter(x=>x.exe&&x.exe.toLowerCase()!=="branch.exe");
      select.replaceChildren(new Option("Select one window…",""));
      rows.forEach((w,i)=>select.add(new Option(w.title+" · "+w.exe+" · PID "+w.pid,String(i))));
    }catch(e){error(e)}
  };
  function render(s){
    const pending=s.prompt;
    const desktop=!!s.desktop;
    $("connectDesktop").disabled=!!pending||!!s.window&&!desktop||s.busy&&!desktop;
    $("scopeText").textContent=desktop?"Desktop control active. F8 ends the session.":"Each change requires approval unless you grant desktop control. Press F8 to interrupt native input.";
    $("waiting").querySelector("h3").textContent=desktop?"Desktop activity":"No pending action";
    $("waiting").querySelector("p").textContent=desktop?(s.desktop.activity.join(" → ")||"Waiting for the agent"):"Check the target and exact steps here before you approve a change.";
    $("voiceOpen").disabled=!!pending;
    if(pending&&$("voiceBox").open)$("voiceBox").close();
    const changed=(pending?.nonce||null)!==nonce;
    $("choose").hidden=!!s.window||desktop;
    $("share").disabled=s.busy||!select.value;
    $("shareRefresh").disabled=s.busy;
    const text=s.window?s.window.title+" · "+s.window.exe+" · PID "+s.window.pid:desktop?"All eligible desktop windows":"Nothing shared";
    if($("granted").textContent!==text)$("granted").replaceChildren(tag("h3",text));
    if(changed){
      nonce=pending?.nonce||null;
      $("waiting").hidden=!!pending;
      $("choices").hidden=$("proposal").hidden=!pending;
      $("operation").textContent=pending?.plan.operation||pending?.plan.op||"";
      $("plan").textContent=pending?JSON.stringify(pending.plan,null,2).replace(/[\u202a-\u202e\u2066-\u2069]/g,c=>"\\u"+c.charCodeAt(0).toString(16)):"";
      $("allow").disabled=$("deny").disabled=!pending;
      if(pending){
        $("proposal").parentElement.scrollTop=0;
        $("deny").focus({preventScroll:true});
      }
    }
    if(s.last!==$("message").dataset.last){
      $("message").className="";
      $("message").dataset.last=s.last;
      $("message").textContent=s.last||"Waiting for a request";
    }
  }
  $("shareRefresh").onclick=update;
  $("share").onclick=async()=>{
    const w=rows[Number(select.value)];
    if(!w||!select.value)return;
    review("Share this window?",showName(w)+"\nThe agent can read UI labels until you revoke or disconnect.",async()=>{
      try{await call("agent_share",{window:w})}catch(e){error(e)}
    })
  };
  $("stop").onclick=async()=>{
    try{
      await call("agent_revoke");
      if($("confirm").open)$("confirm").close("cancel");
      select.value="";
    }catch(e){error(e)}
  };
  async function decide(allow){
    if(!nonce)return;
    $("allow").disabled=$("deny").disabled=true;
    try{await call("agent_decide",{nonce,allow})}catch(e){error(e)}
  }
  $("allow").onclick=()=>decide(true);
  $("deny").onclick=()=>decide(false);
  async function poll(){
    try{render(await call("agent_status"))}
    catch(e){stopped=true;error(e)}
    if(!stopped)setTimeout(poll,180);
  }
  render(state);poll();await update();
})().catch(e=>status(String(e),true));
