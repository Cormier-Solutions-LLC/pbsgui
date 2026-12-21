(() => {
  "use strict";
  const $=id=>document.getElementById(id),labels=["Connection","Certificate","Destination","Test & save"];
  let current=0,reached=0,buttons=[],view={};
  function valid(step){
    if(step===0){
      if(!$("pbs-name").value.trim())throw new Error("Enter a name for this PBS server.");
      if(view.advanced){if(!$("pbs-repository").value.trim()||!$("pbs-fingerprint").value.trim())throw new Error("Enter the manual repository and fingerprint.");}
      else if(!view.setup)throw new Error("Complete the server, port, user, realm and API token name.");
      if(!view.credential)throw new Error("Enter the API token secret for this server and identity.");
    }
    if(!view.advanced&&step===1&&!view.accepted)throw new Error("Preview and accept this exact certificate before continuing.");
    if(!view.advanced&&step===2&&!view.destination)throw new Error("Choose a datastore and namespace, or enter the destination names manually.");
  }
  function render(focus=false){
    if(!buttons.length)return;
    $("pbsw-connection").classList.toggle("hidden",current!==0);
    $("pbs-guided-steps").classList.toggle("hidden",view.advanced||![1,2].includes(current));
    $("pbsw-certificate").classList.toggle("hidden",current!==1);
    $("pbsw-destination").classList.toggle("hidden",current!==2);
    $("pbsw-review").classList.toggle("hidden",current!==3);
    $("pbs-save").classList.toggle("hidden",current!==3);
    $("pbsw-next").classList.toggle("hidden",current===3);$("pbsw-next").disabled=!!view.busy;
    $("pbsw-back").disabled=current===0||!!view.busy;
    buttons.forEach((button,index)=>{button.setAttribute("aria-current",index===current?"step":"false");button.disabled=!!view.busy||index>reached||view.advanced&&[1,2].includes(index);});
    if(current===3){
      const summary=$("pbsw-summary");summary.replaceChildren();
      const rows=[["Name",$("pbs-name").value],["Connection",view.advanced?$("pbs-repository").value:`${view.setup?.host||""}:${view.setup?.port||8007}`],["Certificate",view.advanced?"Manual fingerprint":view.accepted?"Accepted according to the configured certificate policy":"Not accepted"],["Destination",view.advanced?"Included in the manual repository":`${view.destination?.datastore||""} / ${view.destination?.namespace||"root namespace"}`]];
      for(const [label,value] of rows){const term=document.createElement("dt"),description=document.createElement("dd");term.textContent=label;description.textContent=value;summary.append(term,description);}
    }
    if(focus)buttons[current].focus();
  }
  function go(step){
    $("pbsw-error").textContent="";
    try{if(step>current)for(let index=current;index<step;index++)valid(index);current=step;reached=Math.max(reached,step);render(true);return true;}
    catch(error){$("pbsw-error").textContent=error.message;return false;}
  }
  function next(){go(view.advanced?3:Math.min(3,current+1));}
  window.PbsConnectionWizard={refresh(value){view=value;render();},reset(){current=reached=0;$("pbsw-error").textContent="";render();}};
  window.addEventListener("DOMContentLoaded",()=>{
    buttons=labels.map((label,index)=>{const button=document.createElement("button");button.type="button";button.textContent=`${index+1}. ${label}`;button.onclick=()=>go(index);$("pbsw-progress").append(button);return button;});
    $("pbsw-next").onclick=next;$("pbsw-back").onclick=()=>go(view.advanced?0:Math.max(0,current-1));
    $("pbs-form").addEventListener("submit",event=>{if(current!==3){event.preventDefault();event.stopImmediatePropagation();next();}},true);
    $("pbs-form").addEventListener("invalid",event=>{if($("pbsw-connection").contains(event.target)){current=0;render();}},true);
    render();
  });
})();
