// Persist the handoff before requesting installation, then load fresh sign-in assets.
(()=>{
  "use strict";
  const key="pbsgui-update-handoff";
  let target=null,timer=null,busy=false,start=0,seenInstalling=false,redirecting=false,sameVersionSwitch=false,observedRestart=false,recovering=false;
  const buildVersion=value=>String(value||"").replace(/^v/,"").split(" ")[0];
  function clearHandoff(){recovering=false;sessionStorage.removeItem(key);}
  function show(message){
    let screen=document.getElementById("upgrade-status");
    if(!screen){
      screen=document.createElement("dialog");screen.id="upgrade-status";screen.className="upgrade-status";
      screen.addEventListener("cancel",event=>event.preventDefault());screen.setAttribute("role","status");screen.setAttribute("aria-live","polite");
      const panel=document.createElement("div");panel.className="startup-card";
      panel.innerHTML='<h1>Upgrading / Installing</h1><p class="upgrade-target"></p><p class="upgrade-message"></p><p class="muted">Services may be temporarily unavailable. You will be sent to a fresh sign-in page when the updated services are ready. Keep this window open.</p><button type="button" class="upgrade-reconnect">Reconnect now</button><button type="button" class="upgrade-return" hidden>Return to application</button>';
      screen.append(panel);document.body.append(screen);
      panel.querySelector(".upgrade-reconnect").onclick=()=>{if(timer)clearInterval(timer);timer=null;const version=String(target||Date.now()).replace(/^v/,"");target=null;clearHandoff();location.replace(signInUrl(location.href,version));};
      panel.querySelector(".upgrade-return").onclick=()=>{if(timer)clearInterval(timer);timer=null;target=null;try{clearHandoff();}catch{}screen.close();screen.hidden=true;};
    }
    screen.querySelector(".upgrade-target").textContent=target?`Installing ${target}`:"Checking update status";
    screen.querySelector(".upgrade-message").textContent=message||"The installer is applying the update and restarting PBSGui services…";
    screen.hidden=false;if(!screen.open)screen.showModal();
  }
  function begin(view,requested=false){
    if(!view?.available?.tag||(!requested&&!view.installing)){
      if(target&&seenInstalling&&view&&!view.installing)failed(view.message||"Installation is no longer active. Review its result before retrying.");
      return;
    }
    if(target===view.available.tag){seenInstalling ||= !!view.installing;return;}
    window.FormDialogs?.closeAll();for(const dialog of document.querySelectorAll("dialog[open]"))dialog.close();
    target=view.available.tag;start=Date.now();seenInstalling=!!view.installing;redirecting=false;observedRestart=false;recovering=false;
    sameVersionSwitch=!!view.selected_release&&buildVersion(view.current_version)===buildVersion(target);
    try{sessionStorage.setItem(key,String(start));}catch{}
    show(requested?"Preparing the verified update. Waiting for the installer and service restart…":null);
    if(!timer)timer=setInterval(poll,3000);
  }
  function failed(error){
    if(!target)return;
    if(/fetch|network|connection|timed? ?out|sign in|session expired|\b(401|502|503|504)\b/i.test(String(error))){show("Restarting services; waiting for PBSGui to reconnect…");return;}
    show(String(error));document.querySelector(".upgrade-return").hidden=false;
  }
  function signInUrl(href,version){
    const url=new URL(href);url.search="";url.hash="";
    url.searchParams.set("ui",version);url.searchParams.set("signin","1");return url.href;
  }
  async function poll(){
    if(busy||(!target&&!recovering)||redirecting)return;
    const expected=target;busy=true;
    try{
      if(recovering){
        const update=await window.pbsgui.invoke("get_updates");
        if(!recovering)return;
        if(update.available?.tag){
          target=update.available.tag;
          seenInstalling=!!update.installing;
          sameVersionSwitch=!!update.selected_release&&buildVersion(update.current_version)===buildVersion(target);
          recovering=false;
          show(update.installing?null:update.message||"Waiting for the installer to complete.");
        }else if(!update.installing&&!update.selected_release&&update.current_version){
          redirecting=true;clearHandoff();location.replace(signInUrl(location.href,update.current_version));
        }
        return;
      }
      if(window.__TAURI__){
        const view=await window.pbsgui.invoke("get_updates");if(target!==expected)return;
        if(!view.installing&&(!sameVersionSwitch||!view.selected_release)&&buildVersion(view.current_version)===buildVersion(expected)){redirecting=true;clearHandoff();location.replace(signInUrl(location.href,view.current_version));}
      }else{
        const response=await fetch("/health/startup",{cache:"no-store",signal:AbortSignal.timeout(5000)});
        if(!response.ok){observedRestart=true;throw Error("Waiting for web service");}
        const info=await response.json();if(target!==expected)return;
        if(buildVersion(info.version)===buildVersion(expected)){
          if(!info.engine_ready){observedRestart=true;throw Error("Waiting for engine readiness");}
          if(sameVersionSwitch&&!observedRestart){
            const update=await window.pbsgui.invoke("get_updates");
            if(update.installing||update.selected_release)return;
          }
          if(target!==expected)return;redirecting=true;clearHandoff();
          location.replace(signInUrl(location.href,info.version));
        }else show("Waiting for the updated services to become ready…");
      }
    }catch{if(target===expected)show("Restarting services; waiting for PBSGui to reconnect…");}
    finally{
      busy=false;
      if((target||recovering)&&Date.now()-start>30*60*1000){show("Installation has not reported completion. Review the server update log and service status before trying again.");clearInterval(timer);timer=null;document.querySelector(".upgrade-return").hidden=false;}
    }
  }
  window.UpgradeStatus={observe:begin,start:view=>begin(view,true),failed,active:()=>!!target||recovering};
  window.addEventListener("DOMContentLoaded",()=>{try{if(new URL(location.href).searchParams.get("signin")==="1"){clearHandoff();return;}const saved=Number(sessionStorage.getItem(key));if(saved>0&&Date.now()-saved<30*60*1000){start=saved;recovering=true;show();timer=setInterval(poll,3000);poll();}}catch{}});
  if(typeof module!=="undefined")module.exports={signInUrl};
})();
