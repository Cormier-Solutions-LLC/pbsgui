// Settings tabs move existing controls; each editor has one persistent Save/Cancel footer.
(()=>{
  "use strict";
  const $=id=>document.getElementById(id),records=new Map();let needsApply=false;
  function fields(root){return [...root.querySelectorAll("input,select,textarea")].filter(node=>node.dataset?.transient!=="true").map(node=>({node,value:["password","file"].includes(node.type)?"":node.value,checked:node.checked}));}
  function changed(record){return record.baseline?.some(({node,value,checked})=>node.type==="checkbox"||node.type==="radio"?node.checked!==checked:node.value!==value);}
  function banner(){const node=$("settings-change-banner");if(!node)return;const dirty=[...records.values()].some(r=>r.dirty);node.classList.toggle("hidden",!needsApply&&!dirty);node.textContent=dirty?"You have unsaved changes. Save each editor first. Saved web-interface changes require Apply Changes to restart the web GUI service.":"Saved changes need to be applied. Press Apply Changes in Settings to restart the web GUI service.";}
  function pending(value){needsApply=!!value;banner();}
  function snapshot(record){record.baseline=fields(record.node);record.dirty=false;banner();}
  function loaded(id){const record=records.get(id);if(record?.dialog.open&&!record.dirty)snapshot(record);}
  function saved(id){const record=records.get(id);if(!record)return;snapshot(record);window.FormDialogs?.close(id);}
  function group(root,start,end){const nodes=[...root.children],a=nodes.indexOf(start),b=end?nodes.indexOf(end):nodes.length;return nodes.slice(a,b);}
  function specs(node){const id=node.id;
    if(id==="logging-panel"){const form=$("logging-form");return [{name:"Display & progress",host:form,nodes:[$("log-display")],form:"logging-form",button:"logging-save"},{name:"Syslog forwarding",host:form,nodes:[$("log-syslog")],form:"logging-form",button:"logging-save"},{name:"Retention & cleanup",host:form,nodes:[$("log-retention")],form:"logging-form",button:"logging-save"}];}
    if(id==="notify-form")return [{name:"Notification settings",nodes:group(node,$("n-events-heading"),$("n-email-heading")),form:"notify-form"},{name:"Webhooks",nodes:group(node,$("n-webhook-heading"),$("n-integrations-heading")),form:"notify-form"},{name:"Email",nodes:group(node,$("n-email-heading"),$("n-webhook-heading")),form:"notify-form"},{name:"Integrations",nodes:group(node,$("n-integrations-heading")),form:"notify-form"}];
    if(id==="settings-certificates-panel")return [{name:"Certificates",nodes:[$("settings-machine-form")],form:"settings-machine-form",button:"settings-machine"},{name:"Install a replacement",nodes:[$("settings-cert-form")],form:"settings-cert-form",button:"settings-cert-install"},{name:"Outbound TLS certificates",nodes:[$("outbound-tls-panel")],form:"tls-policy-form",button:()=>$("tls-policy-form")?.querySelector('button[type="submit"]')}];
    if(id==="configuration-panel"){const headings=[...node.querySelectorAll("h3")];return [{name:"Automatic backups",nodes:group(node,headings[0],headings[1]),form:"configuration-schedule-form"},{name:"Download backup",nodes:group(node,headings[1],headings[2]),form:"configuration-export"},{name:"Restore configuration",nodes:group(node,headings[2]),button:"configuration-restore"}];}
    if(id==="updates-panel"){
      const form=$("updates-form"),general=$("updates-general-heading"),install=$("updates-installation-heading");
      return [{name:"Update checks",host:form,nodes:group(form,general,install),form:"updates-form",button:"updates-save"},{name:"Downloads and installation",host:form,nodes:group(form,install),form:"updates-form",button:"updates-save"},{name:"Available update",nodes:group(node,$("updates-actions-heading")),form:"updates-form",button:"updates-save"}];
    }
    if(id==="runtime-settings-panel")return [{name:"SQL backup timeout",nodes:group(node,$("runtime-timeout-heading"),$("runtime-restart-heading")),form:"sql-timeout-form"},{name:"Restart engine",nodes:group(node,$("runtime-restart-heading")),button:"engine-restart"}];
    if(id==="cli-components-panel")return [{name:"Install on server",nodes:group(node,$("cli-install-heading"),$("cli-download-heading")),button:"cli-component-install"},{name:"Download CLI",nodes:group(node,$("cli-download-heading")),button:"cli-component-download"}];
    if(id==="app-users-modal"){
      const content=node.querySelector(".users-settings-content"),connection=$("proxmox-setup");connection.open=true;connection.querySelector("summary").classList.add("hidden");$("app-users-close").classList.add("hidden");
      const status=$("proxmox-join-status");content.append(status);
      const trustNodes=[$("proxmox-preview"),$("proxmox-certificate"),$("proxmox-trust").closest("label"),$("proxmox-save-trust")];
      const help=document.createElement("p");help.textContent="Use the endpoint from the Proxmox authentication tab. Preview and accept its certificate here. For a new connection, then return to Proxmox authentication and save with the temporary root credential.";
      return [{name:"Users",host:content,nodes:[$("app-users-add"),$("app-users-list"),$("app-users-status")]},{name:"Proxmox authentication",host:content,nodes:[connection],form:"proxmox-join-form"},{name:"Certificate trust",host:content,nodes:[help,...trustNodes],button:"proxmox-save-trust"}];
    }
    const form=node.matches("form")?node:node.querySelector("form");return [{name:node.querySelector("h2")?.textContent||"Settings",nodes:[...node.children].filter(n=>!n.matches("h2")),form:form?.id,button:id==="settings-firewall-panel"?"settings-firewall-enable":undefined}];
  }
  function attach(record){
    const {node,dialog,header,body}=record;if(node.id==="staging-cleanup-panel"||!node.matches(".settings-panel, #notify-form, #metrics-form"))return;
    const tabs=specs(node);if(!tabs.length)return;const strip=document.createElement("div"),footer=document.createElement("div"),save=document.createElement("button"),cancel=document.createElement("button");
    strip.className="settings-tab-strip";strip.setAttribute("role","tablist");strip.setAttribute("aria-label",record.label());
    footer.className="settings-editor-footer";save.type=cancel.type="button";save.textContent="Save";save.className="primary";cancel.textContent="Cancel";footer.append(cancel,save);record.title.classList.add("sr-only");header.insertBefore(strip,header.lastElementChild);dialog.append(footer);dialog.classList.add("settings-editor");
    record.tabs=tabs;record.active=0;record.save=save;record.baseline=[];record.dirty=false;records.set(node.id,record);
    const source=t=>typeof t.button==="function"?t.button():t.button?$(t.button):t.form?$(t.form)?.querySelector('button[type="submit"],button:not([type])'):null;
    function controls(){const button=source(tabs[record.active]);save.disabled=!!button?.disabled||(!tabs[record.active].form&&!button);save.title=button?.textContent||"Save this group";}
    function select(index,focus=false){record.active=index;tabs.forEach((t,i)=>{t.pane.classList.toggle("hidden",i!==index);t.tab.setAttribute("aria-selected",String(i===index));t.tab.tabIndex=i===index?0:-1;});controls();if(focus)tabs[index].tab.focus();}
    record.select=select;
    tabs.forEach((tab,index)=>{
      const pane=document.createElement("div"),button=document.createElement("button");pane.className="settings-tab-pane";pane.id=`${node.id}-pane-${index}`;pane.setAttribute("role","tabpanel");button.type="button";button.id=`${pane.id}-tab`;button.textContent=tab.name;button.setAttribute("role","tab");button.setAttribute("aria-controls",pane.id);pane.setAttribute("aria-labelledby",button.id);button.onclick=()=>select(index);
      button.onkeydown=event=>{let next=index;if(event.key==="ArrowRight")next=(index+1)%tabs.length;else if(event.key==="ArrowLeft")next=(index+tabs.length-1)%tabs.length;else if(event.key==="Home")next=0;else if(event.key==="End")next=tabs.length-1;else return;event.preventDefault();select(next,true);};
      const host=tab.host||node;host.append(pane);pane.append(...tab.nodes.filter(Boolean));tab.pane=pane;tab.tab=button;strip.append(button);const original=source(tab);if(original){original.classList.add("settings-original-save");new MutationObserver(controls).observe(original,{attributes:true,attributeFilter:["disabled"]});}
    });
    // Non-form groups keep their operation controls; footer Save delegates to the original handler.
    cancel.onclick=()=>window.FormDialogs?.close(node.id);
    save.onclick=()=>{const tab=tabs[record.active],form=tab.form?$(tab.form):null;if(form){const invalid=form.querySelector(":invalid");if(invalid){const index=tabs.findIndex(t=>t.pane.contains(invalid));if(index>=0)select(index);form.reportValidity();return;}form.requestSubmit();}else source(tab)?.click();};
    node.addEventListener("input",()=>{record.dirty=changed(record);banner();});node.addEventListener("change",()=>{record.dirty=changed(record);banner();});
    node.addEventListener("pbsgui-form-opened",()=>{snapshot(record);select(record.active);});
    dialog.addEventListener("close",()=>{for(const {node:field,value,checked} of record.baseline||[]){if(!["password","file"].includes(field.type)){field.value=value;field.checked=checked;field.dispatchEvent(new Event("change",{bubbles:true}));}}record.dirty=false;banner();});
    select(0);
  }
  function update(value){const node=$("update-pending-banner");if(!node)return;node.replaceChildren();node.classList.toggle("hidden",!value.available);if(!value.available)return;const link=document.createElement("a"),button=document.createElement("button");link.textContent=value.available.tag;link.href=`${value.repository}/releases/tag/${encodeURIComponent(value.available.tag)}`;link.target="_blank";link.rel="noopener";button.type="button";button.textContent="Review update";button.onclick=()=>{$("tab-settings").click();window.FormDialogs?.open("updates-panel");records.get("updates-panel")?.select(2);};node.append(document.createTextNode("A new PBSGui update is pending: "),link);if(window.pbsgui?.user?.role==="admin")node.append(button);}
  window.SettingsEditors={attach,pending,loaded,saved,update};
})();
