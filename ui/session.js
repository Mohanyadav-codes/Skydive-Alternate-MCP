"use strict";
// Only this local dialog grants desktop control. The MCP API has no grant tool.
(async()=>{
  const initial=await call("agent_status");
  const agent=initial.enabled, button=$("connectDesktop"), dialog=$("grantBox");
  if(initial.voiceTurn){button.hidden=true;return}
  const original=$("voiceRoute").textContent;
  const off=agent?"Desktop access":"Connect Codex";
  let active=false;
  function render(s){
    active=!!s.desktop;
    document.body.dataset.control=active?"on":"off";
    $("sessionBar").hidden=!active;
    if(!active){
      button.textContent=off;
      if(original)$("voiceRoute").textContent=original;
      return;
    }
    const t=s.desktop.seconds;
    const left=Math.floor(t/60)+":"+String(t%60).padStart(2,"0");
    button.textContent="Revoke · "+left;
    $("timeLeft").textContent="Desktop control · "+left+" left";
    $("recentOps").textContent=s.desktop.activity.join(" → ")||"Waiting for a command";
    if(!agent)$("voiceRoute").textContent="Send a command to your signed-in Codex account. Codex decides the steps across apps. F8 ends desktop control.";
  }
  async function revoke(){
    await call("agent_revoke");
    render(await call("agent_status"));
    if($("voiceBox").open)$("voiceBox").close();
  }
  $("revokeVoice").onclick=revoke;
  button.onclick=()=>{
    if(active)return revoke();
    $("grantText").textContent=agent?"Grant this connected MCP client access to your desktop for this session.":"Use your signed-in Codex account to plan and carry out commands across Windows apps. Each command uses your account allowance.";
    $("grantError").textContent="";
    dialog.showModal();
  };
  $("grantCancel").onclick=()=>dialog.close();
  $("grantAllow").onclick=async()=>{
    $("grantAllow").disabled=true;
    try{
      await call("grant_desktop");
      render(await call("agent_status"));
      dialog.close();
      if(!agent)$("voiceOpen").click();
    }catch(e){$("grantError").textContent=String(e)}
    finally{$("grantAllow").disabled=false}
  };
  if(!agent)$("stop").addEventListener("click",()=>{if(active)revoke()});
  render(initial);
  setInterval(async()=>{
    render(await call("agent_status"));
  },500);
})().catch(e=>status(String(e),true));
