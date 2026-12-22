(()=>{
  "use strict";
  async function poll(probe,report,pause){for(;;){try{return await probe(report);}catch(error){report("waiting",String(error));await pause();}}}
  function shouldRefresh(expected,actual,current){return !!expected&&!!actual&&expected!==actual&&current!==actual;}
  function watchVersion(){
    if(window.__TAURI__||typeof document.querySelector!=="function")return;
    const expected=document.querySelector('meta[name="pbsgui-ui-version"]')?.content;
    const check=async()=>{try{const response=await fetch("/health/startup",{cache:"no-store",signal:AbortSignal.timeout(5000)});if(response.ok){const info=await response.json(),url=new URL(location.href);if(shouldRefresh(expected,info.version,url.searchParams.get("ui"))){url.searchParams.set("ui",info.version);location.replace(url.href);return;}}}catch{}setTimeout(check,30000);};
    setTimeout(check,30000);
  }
  let pending=null;
  window.StartupHealth={wait(probe){if(pending)return pending;
    const $=id=>document.getElementById(id),screen=$("app-startup"),retry=$("startup-retry");let wake=null;
    document.body.classList.add("app-locked");$("web-login").classList.add("hidden");$("web-login-submit").disabled=true;screen.classList.remove("hidden");
    retry.onclick=()=>wake?.();
    const report=(stage,message)=>{
      retry.disabled=stage!=="waiting";
      if(stage==="engine"){$("startup-engine").textContent="Backup engine: checking…";$("startup-authentication").textContent="Sign-in services: waiting";}
      if(stage==="authentication"){$("startup-engine").textContent="Backup engine: ready";$("startup-authentication").textContent="Sign-in services: checking…";}
      $("startup-status").textContent=stage==="waiting"?`${message}. Retrying automatically. If this continues, check the PBSGui engine service on the server.`:message;
    };
    const pause=()=>new Promise(resolve=>{const timer=setTimeout(done,2500);function done(){clearTimeout(timer);wake=null;resolve();}wake=done;});
    pending=poll(probe,report,pause).then(value=>{$("startup-authentication").textContent="Sign-in services: ready";screen.classList.add("hidden");$("web-login-submit").disabled=false;watchVersion();return value;});
    return pending;
  }};
  if(typeof module!=="undefined")module.exports={poll,shouldRefresh};
})();
