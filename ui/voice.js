"use strict";
(async()=>{
  const session=await call("agent_status");
  if(session.voiceTurn)return;
  const agent=session.enabled;
  const box=$("voiceBox"), open=$("voiceOpen"), input=$("transcript"), send=$("voiceSend");
  const mic=$("record"), reset=$("voiceReset"), answer=$("voiceAnswer");
  const action=(mode,text="")=>call("audio_action",{mode,text});
  const phaseNames={preparing:"Preparing…",starting:"Starting microphone…",recording:"Listening · 20 s max",
    transcribing:"Transcribing locally…",example:"Generating sample…",speaking:"Speaking…",codex:"Check the MCP review window"};
  let phase="", lastId=-1, lastReply="", signal=0, queued=false, sent=false, busy=false, revision=0;
  $("voiceRoute").textContent=agent
    ?"Audio stays here. Send shares only the edited text with this session. Ask your agent to call branch_listen, follow the command, then call branch_reply."
    :"Send to Codex grants desktop control and runs the command using your signed-in account. Codex can read and change apps without further Branch approvals. F8 or Revoke stops access.";
  if(!agent)send.textContent="Send to Codex";
  function error(e=""){
    $("voiceError").hidden=!e;
    $("voiceError").textContent=String(e);
  }
  function controls(){
    const live=phase==="recording", active=!!phase;
    mic.textContent=live?"Finish":"Record";
    mic.dataset.live=open.dataset.live=String(live);
    mic.disabled=busy||queued||(active&&!live);
    $("example").disabled=busy||queued||active;
    input.readOnly=active||queued||busy;
    send.disabled=busy||active||queued||!input.value.trim()||input.value.length>1200;
    reset.disabled=busy;
    reset.textContent=active?"Stop":queued?"Withdraw":"Clear";
    $("readAnswer").disabled=active||busy;
    $("voicePhase").textContent=phase==="codex"&&document.body.dataset.control==="on"?"Codex is working…":phaseNames[phase]||"Local · English";
  }
  async function run(fn){
    if(busy)return;
    revision++;busy=true;error();controls();
    try{await fn();await update()}
    catch(e){error(e)}
    finally{busy=false;controls()}
  }
  function show(){
    if(!box.open&&!open.disabled&&!document.querySelector("dialog[open]"))box.showModal();
    return box.open;
  }
  function speak(){return action("speak",answer.textContent.slice(0,1200))}
  function display(id,text){
    if(lastReply===id)return;
    lastReply=id;
    answer.textContent=text;
    $("voiceResponse").hidden=false;
    if($("autoSpeak").checked&&!phase)speak().catch(error);
  }
  async function update(){
    const version=revision;
    const s=await call("audio_status");
    if(version!==revision)return;
    phase=s.phase;
    const inbox=s.inbox;
    queued=inbox.queued;
    sent=inbox.sent;
    $("hotkey").checked=s.hotkey;
    if(!phase&&lastId!==s.id){
      lastId=s.id;
      if(s.message)error(s.message);
      if(s.text)input.value=s.text;
      if(s.answer)display("turn"+s.id,s.answer);
    }
    if(inbox.answer)display(...inbox.answer);
    const waiting=inbox.listening;
    open.textContent=phase==="recording"?"Recording":!box.open&&!$("voiceResponse").hidden?"Voice · Reply":waiting?"Voice · Ready":"Voice";
    $("voiceInfo").textContent=agent
      ? queued?"Queued for 90 s · Ask the agent to call branch_listen."
      : sent?"Delivered · Waiting for reply"
      : waiting?"Agent waiting · Send when ready"
      : inbox.answer?"Reply received":"Send when ready"
      : document.body.dataset.control==="on"?"Desktop control · F8 to end":phase==="codex"?"Check for approvals":"New Codex session";
    controls();
    if(s.signal!==signal){
      signal=s.signal;
      if(s.hotkey&&!busy&&!mic.disabled&&show())mic.click();
    }
  }
  open.onclick=show;
  $("voiceClose").onclick=()=>box.close();
  box.onclose=()=>{
    if(["recording","preparing","starting"].includes(phase))action("cancel").catch(error);
  };
  input.oninput=controls;
  mic.onclick=()=>run(async()=>{
    if(phase==="recording")return action("finish");
    await action("record");
    if(!box.open)await action("cancel");
  });
  $("example").onclick=()=>run(()=>action("example"));
  $("readAnswer").onclick=()=>run(speak);
  $("hotkey").onchange=()=>run(async()=>{
    const toggle=$("hotkey");
    try{await call("voice_shortcut",{enabled:toggle.checked})}
    catch(e){toggle.checked=false;throw e}
  });
  function clearReply(){
    answer.textContent="";
    $("voiceResponse").hidden=true;
  }
  send.onclick=()=>run(async()=>{
    const text=input.value.trim();
    if(agent)await call("voice_queue",{text});
    else await action("codex",text);
    clearReply();
    input.value="";
  });
  reset.onclick=()=>run(async()=>{
    if(phase){await action("cancel");return}
    await action("cancel");
    if(agent)await call("voice_queue",{text:null});
    input.value="";clearReply();
  });
  $("stop").addEventListener("click",()=>{
    revision++;
    $("autoSpeak").checked=false;
    call("voice_shortcut",{enabled:false}).catch(error);
    input.value="";clearReply();error();
    if(!agent)action("cancel").catch(error);
  });
  async function poll(){
    if(!busy)try{await update()}catch(e){error(e)}
    setTimeout(poll,box.open||phase||$("hotkey").checked?150:650);
  }
  poll();
})().catch(e=>status(String(e),true));
