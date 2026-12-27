// One shared restore workflow for browser and desktop. Secrets live only in this form/attempt.
(()=>{
 "use strict";
 const $=id=>document.getElementById(id),invoke=(...args)=>window.pbsgui.invoke(...args);
 let state=null,step=0,busy=false,epoch=0;
 const labels=['Server & credentials','Destination database','Recovery model','Files & safety backup','Post-restore action'];
 function context(){return {...state.source,target_connection_id:$('rw-server').value||null,use_saved_credentials:$('rw-credentials').value==='saved',credentials:$('rw-credentials').value==='saved'?null:{auth:{kind:$('rw-auth').value,username:$('rw-user').value.trim()},password:$('rw-pass').value}};}
 function recovery(){return $('rw-recovery').querySelector('input:checked').value;}
 function failure(){return $('rw-failure').querySelector('input:checked').value;}
 function overwrite(){return $('rw-destination').value==='existing';}
 function target(){return overwrite()?$('rw-existing').value:$('rw-new').value.trim();}
 function current(){return state?.info?.databases.find(d=>d.name===target());}
 function post(){
  if($('rw-post').value==='sql')return {kind:'sql',script:$('rw-script').value};
  if($('rw-post').value!=='procedure')return {kind:'none'};
  const proc=state.procedures[Number($('rw-procedure').value)];if(!proc)throw Error('Select a stored procedure.');
  const args=proc.parameters.flatMap((p,i)=>{const mode=$(`rw-param-mode-${i}`).value;return mode==='default'?[]:[{name:p.name,value:mode==='null'?null:$(`rw-param-value-${i}`).value}];});
  return {kind:'procedure',database:$('rw-procedure-db').value,schema:proc.schema,name:proc.name,arguments:args};
 }
 function plan(){return {target_database:target(),overwrite:overwrite(),recovery:recovery(),placement:overwrite()&&$('rw-existing-layout').checked?{kind:'existing'}:{kind:'directories',data:$('rw-data').value.trim(),log:$('rw-log').value.trim()},safety_directory:overwrite()?$('rw-safety').value.trim():null,post_action:post(),failure:failure()};}
 function clear(){for(const id of ['rw-user','rw-pass','rw-script'])if($(id))$(id).value='';$('rw-parameters')?.replaceChildren();}
 function end(value){if(!state)return;const resolve=state.resolve;state=null;epoch++;clear();window.FormDialogs?.close('rtarget-modal');resolve(value);}
 function cancel(){end(null);}
 function options(node,rows,value,label){node.replaceChildren();for(const [index,row]of rows.entries()){const item=document.createElement('option');item.value=value(row,index);item.textContent=label(row,index);if(row.disabled)item.disabled=true;node.append(item);}}
 function paint(){
  if(!state)return;
  $('rtarget-modal').inert=busy;$('rtarget-modal').setAttribute('aria-busy',String(busy));
  for(let i=0;i<labels.length;i++){$(`rw-step-${i}`).hidden=i!==step;const button=$(`rw-tab-${i}`);button.disabled=busy||i>step;button.setAttribute('aria-current',i===step?'step':'false');}
  $('rw-temporary').hidden=$('rw-credentials').value==='saved';$('rw-existing-wrap').hidden=!overwrite();$('rw-new-wrap').hidden=overwrite();
  $('rw-existing-layout').disabled=!overwrite();$('rw-custom-paths').hidden=overwrite()&&$('rw-existing-layout').checked;$('rw-safety-wrap').hidden=!overwrite();
  $('rw-sql-wrap').hidden=$('rw-post').value!=='sql';$('rw-procedure-wrap').hidden=$('rw-post').value!=='procedure';
  $('rw-back').disabled=busy||step===0;$('rtarget-ok').disabled=busy||(step===4&&!!state.review&&!$('rw-confirm').checked);
  $('rtarget-ok').textContent=busy?'Working…':step<4?(step===0?'Verify access & next':'Next'):state.review?'Run restore':'Review restore';
  $('rw-review').hidden=!state.review;
 }
 function invalidate(){if(!state)return;state.review=null;$('rw-confirm').checked=false;paint();}
 async function work(action){if(!state||busy)return;const revision=epoch;busy=true;$('rw-status').textContent='';paint();try{await action(revision);}catch(error){if(state&&revision===epoch)$('rw-status').textContent=error?.message||String(error);}finally{if(state&&revision===epoch){busy=false;paint();}}}
 function validStep(){
  if(step===0&&$('rw-credentials').value==='temporary'&&(!$('rw-user').value.trim()||!$('rw-pass').value))throw Error('Enter the one-time SQL or Windows restore administrator credentials.');
  if(step===1){if(!target())throw Error('Select an existing database or enter a new database name.');if(!overwrite()&&state.info.databases.some(d=>d.name.toLowerCase()===target().toLowerCase()))throw Error('That database already exists. Select overwrite explicitly or choose another name.');}
  if(step===3){if((!overwrite()||!$('rw-existing-layout').checked)&&(!$('rw-data').value.trim()||!$('rw-log').value.trim()))throw Error('Select the SQL server data and log directories.');if(overwrite()&&!$('rw-safety').value.trim())throw Error('Choose a server directory for the required retained safety backup.');}
 }
 function paths(){
  const box=$('rw-existing-files');box.replaceChildren();const db=current();
  if(!db){box.textContent='A new database will use the configured server directories.';return;}
  for(const file of db.files){const row=document.createElement('p'),name=document.createElement('strong'),path=document.createElement('code');name.textContent=`${file.is_log?'Log':'Data'} · ${file.logical}: `;path.textContent=file.physical;row.append(name,path);box.append(row);}
 }
 function procedureDatabases(){const selected=$('rw-procedure-db').value;const databases=state.info.databases.filter(d=>d.state==='ONLINE'&&d.name.toLowerCase()!==target().toLowerCase());options($('rw-procedure-db'),databases,d=>d.name,d=>d.name);$('rw-procedure-db').value=databases.some(d=>d.name===selected)?selected:databases.some(d=>d.name==='master')?'master':databases[0]?.name||'';state.procedures=[];$('rw-procedure').replaceChildren();$('rw-parameters').replaceChildren();}
 function parameters(){
  const box=$('rw-parameters');box.replaceChildren();const proc=state.procedures[Number($('rw-procedure').value)];if(!proc)return;
  if(!proc.parameters.length){box.textContent='This procedure has no parameters.';return;}
  for(const [i,param]of proc.parameters.entries()){
   const row=document.createElement('div');row.className='restore-parameter';const label=document.createElement('label'),modeLabel=document.createElement('label'),mode=document.createElement('select'),input=document.createElement('input');
   label.textContent=`${param.name} (${param.type}${param.output?', output':''})`;input.id=`rw-param-value-${i}`;input.type='text';input.autocomplete='off';label.append(input);modeLabel.textContent='Parameter value';mode.id=`rw-param-mode-${i}`;options(mode,[['value','Use entered value'],['null','SQL NULL'],['default','Use procedure default']],v=>v[0],v=>v[1]);mode.onchange=()=>{input.disabled=mode.value!=='value';invalidate();};modeLabel.append(mode);row.append(label,modeLabel);box.append(row);
   if(param.table_type){const warning=document.createElement('p');warning.textContent='Table-valued parameters require a custom SQL batch.';box.append(warning);}
  }
 }
 async function loadProcedures(){return work(async revision=>{if(!$('rw-procedure-db').value)throw Error('Select a procedure database other than the target database.');const value=await invoke('sql_restore_wizard',{context:context(),action:{kind:'procedures',database:$('rw-procedure-db').value,target_database:target()}});if(!state||epoch!==revision)return;state.procedures=value.procedures;options($('rw-procedure'),state.procedures,(_,i)=>String(i),p=>`${p.schema}.${p.name}`);parameters();});}
 async function next(){return work(async revision=>{
  validStep();
  if(step===0){const info=await invoke('sql_restore_wizard',{context:context(),action:{kind:'inspect'}});if(!state||epoch!==revision)return;state.info=info;options($('rw-existing'),info.databases.filter(d=>d.id>4&&d.state==='ONLINE'&&!d.ag),d=>d.name,d=>d.name);$('rw-existing').value=state.source.database;$('rw-data').value=info.instance.data_directory||'';$('rw-log').value=info.instance.log_directory||'';$('rw-safety').value=info.instance.backup_directory||'';$('rw-identity').textContent=`Access verified on ${info.server} as ${info.instance.identity}. Restore administrator permission was confirmed.`;}
  if(step===1)procedureDatabases();
  if(step===4){
   if(state.review){if(!$('rw-confirm').checked)throw Error('Review and confirm this restore first.');const result={context:context(),previewToken:state.review.preview_token};end(result);return;}
   const review=await invoke('sql_restore_wizard',{context:context(),action:{kind:'preview',plan:plan()}});if(!state||epoch!==revision)return;state.review=review;
   const output=$('rw-review-summary');output.replaceChildren();for(const text of [`Target: ${review.server} / ${review.plan.target_database}`,review.plan.overwrite?'Overwrite: sessions will be disconnected; a copy-only safety backup must pass checksum verification first.':'Create a new database; existing source and destination backups are preserved.',`Recovery model: ${review.plan.recovery.toUpperCase()}`,`Post-action failure: ${review.plan.failure}`,review.plan.safety_directory?`Retain safety backup in: ${review.plan.safety_directory}`:'',...review.files.map(f=>`${f.logical} → ${f.physical}`)]){if(!text)continue;const p=document.createElement('p');p.textContent=text;output.append(p);}$('rw-confirm').checked=false;return;
  }
  step++;paths();
 });}
 async function browse(field,path){return work(async revision=>{
  state.browseField=field;const panel=$('rw-browser');panel.hidden=false;options($('rw-drive'),state.info.drives||[],v=>v,v=>v);
  const desired=path||$(field).value||state.info.drives?.[0];if(!desired)throw Error('Server drives are unavailable; enter an absolute directory path manually.');
  const value=await invoke('sql_restore_wizard',{context:context(),action:{kind:'browse',path:desired}});if(!state||epoch!==revision)return;state.browserPath=value.path;$('rw-browser-path').textContent=value.path;$('rw-drive').value=(state.info.drives||[]).find(d=>value.path.toLowerCase().startsWith(d.toLowerCase()))||'';
  const list=$('rw-directory-list');list.replaceChildren();for(const directory of value.directories){const button=document.createElement('button');button.type='button';button.textContent=directory.name;button.onclick=()=>browse(field,directory.path);list.append(button);}if(!value.directories.length)list.textContent='No child directories visible to the SQL service account.';
 });}
 function open(jobId,database,point){
  cancel();if(window.pbsgui.user?.role!=='admin')return Promise.reject(Error('An application administrator is required to restore databases.'));
  if(window.pbsgui.web&&location.protocol!=='https:')return Promise.reject(Error('Open PBSGui over HTTPS before entering restore credentials.'));
  step=0;busy=false;epoch++;clear();$('rw-new').value=database+'_restored';$('rw-destination').value='new';$('rw-credentials').value='temporary';$('rw-recovery').querySelector('input[value=full]').checked=true;$('rw-existing-layout').checked=true;$('rw-post').value='none';$('rw-failure').querySelector('input[value=revert]').checked=true;$('rw-confirm').checked=false;$('rw-status').textContent='';$('rw-identity').textContent='';$('rw-browser').hidden=true;
  $('rw-relay-setup').hidden=true;
  return new Promise(resolve=>{
   state={source:{job_id:jobId,database,point},resolve,review:null,info:null,procedures:[]};
   const revision=epoch, original='Original instance from the backup job';
   options($('rw-server'),[{id:'',label:original}],row=>row.id,row=>row.label);
   paint();
   if(!window.FormDialogs?.open('rtarget-modal')){end(null);return;}
   window.BackupServices.sqlInventory().then(({connections,agents})=>{
    if(!state||revision!==epoch)return;
    const targets=window.BackupServices.restoreTargets(connections,agents,original);
    options($('rw-server'),targets,row=>row.id,row=>row.label);
    $('rw-relay-setup').hidden=!targets.some(row=>row.disabled);
   }).catch(error=>{if(state&&epoch===revision)$('rw-status').textContent=String(error);});
  });
 }
 window.SqlRestoreWizard={open,cancel};
 window.addEventListener('DOMContentLoaded',()=>{
  const form=$('rtarget-modal');if(!form)return;
  form.innerHTML=`<div class="restore-wizard-steps" aria-label="Restore steps">${labels.map((label,i)=>`<button id="rw-tab-${i}" type="button">${i+1}. ${label}</button>`).join('')}</div>
   <section id="rw-step-0"><h3>1. Target server and credentials</h3><p>Choose the SQL server receiving this restore. Saved credentials must pass the same sysadmin check as temporary credentials.</p><label>Target SQL server<select id="rw-server"></select></label><button id="rw-relay-setup" type="button" hidden>Set up relay hosts in SQL Servers</button><label>Restore credentials<select id="rw-credentials"><option value="temporary">Enter one-time administrator credentials</option><option value="saved">Use this connection's saved credentials</option></select></label><div id="rw-temporary"><label>Authentication<select id="rw-auth"><option value="sql_login">SQL administrator</option><option value="windows_account">Windows administrator</option></select></label><div class="restore-credentials-grid"><label>Administrator username<input id="rw-user" type="text" autocomplete="off"></label><label>Administrator password<input id="rw-pass" type="password" autocomplete="off"></label></div><p class="help muted">Used only for this restore attempt. Credentials are never written to task history.</p></div><p id="rw-identity" role="status"></p></section>
   <section id="rw-step-1" hidden><h3>2. Choose the destination database</h3><label>Restore destination<select id="rw-destination"><option value="new">Create a new database</option><option value="existing">Overwrite an existing database</option></select></label><label id="rw-new-wrap">New database name<input id="rw-new" type="text" maxlength="128"></label><label id="rw-existing-wrap" hidden>Database to overwrite<select id="rw-existing"></select></label><p class="restore-warning">Overwriting disconnects active sessions and replaces the target's contents. A verified safety backup is required before any overwrite.</p></section>
   <section id="rw-step-2" hidden><h3>3. Recovery model after restore</h3><fieldset id="rw-recovery" class="restore-fields"><legend>Recovery model</legend><label class="check"><input type="radio" name="rw-recovery" value="full" checked> Full — supports a new transaction-log backup chain</label><label class="check"><input type="radio" name="rw-recovery" value="simple"> Simple — no transaction-log backups</label></fieldset><p class="help muted">After restoring, take a fresh full backup before relying on log backups or point-in-time recovery.</p></section>
   <section id="rw-step-3" hidden><h3>4. File placement and safety backup</h3><label class="check"><input id="rw-existing-layout" type="checkbox" checked> Use the existing target database structure</label><div id="rw-existing-files" class="restore-file-paths"></div><div id="rw-custom-paths"><label>SQL server data directory<input id="rw-data" type="text"></label><button type="button" id="rw-browse-data">Browse server data folder</button><label>SQL server log directory<input id="rw-log" type="text"></label><button type="button" id="rw-browse-log">Browse server log folder</button></div><div id="rw-safety-wrap"><label>Retained safety-backup directory on the SQL server<input id="rw-safety" type="text"></label><button type="button" id="rw-browse-safety">Browse safety-backup folder</button><p class="help muted">The copy-only backup is verified and retained after the restore, including success. Allow enough disk space for a full copy of the existing target.</p></div><div id="rw-browser" class="restore-folder-browser" hidden><h4>Browse the SQL server</h4><label>Server drive<select id="rw-drive"></select></label><p id="rw-browser-path"></p><div class="actions"><button id="rw-parent" type="button">Parent folder</button><button id="rw-use-folder" type="button">Use this folder</button><button id="rw-close-browser" type="button">Close browser</button></div><div id="rw-directory-list"></div></div></section>
   <section id="rw-step-4" hidden><h3>5. Post-restore action and failure policy</h3><label>After restore<select id="rw-post"><option value="none">No custom action</option><option value="sql">Run a custom SQL script</option><option value="procedure">Run an existing stored procedure</option></select></label><div id="rw-sql-wrap" hidden><label>T-SQL batch<textarea id="rw-script" rows="7" spellcheck="false"></textarea></label><p class="help muted">Runs in the restored database. Use a single T-SQL batch without GO separators. Changes to other databases or external systems cannot be reverted by restoring this database.</p></div><div id="rw-procedure-wrap" hidden><label>Procedure database<select id="rw-procedure-db"></select></label><button id="rw-load-procedures" type="button">Load procedures</button><label>Stored procedure<select id="rw-procedure"></select></label><div id="rw-parameters"></div><p class="help muted">Master is selected by default. The target database is excluded. Enter literal parameter values, SQL NULL, or use the procedure's own default. Complex parameters can use a custom T-SQL batch.</p></div><fieldset id="rw-failure" class="restore-fields"><legend>If the post-restore action fails</legend><label class="check"><input type="radio" name="rw-failure" value="revert" checked> Revert restore using the retained safety backup</label><label class="check"><input type="radio" name="rw-failure" value="offline"> Take the database offline so it cannot be used</label><label class="check"><input type="radio" name="rw-failure" value="ignore"> Ignore the failure, leave the database available, and notify</label></fieldset><p class="help muted">The database stays restricted until validation finishes. For a new database, revert removes only the database created by this restore. Destination backups are preserved.</p><div id="rw-review" class="restore-review" hidden><h4>Review before starting</h4><div id="rw-review-summary"></div><label class="check"><input id="rw-confirm" type="checkbox"> I reviewed the target, overwrite policy, file paths and post-restore action.</label></div></section><p id="rw-status" class="settings-status" role="status" aria-live="polite"></p>`;
  const back=document.createElement('button');back.id='rw-back';back.type='button';back.textContent='Back';$('rtarget-actions').prepend(back);back.onclick=()=>{if(step>0&&!busy){step--;paint();}};
  $('rw-relay-setup').onclick=()=>{cancel();$('tab-sql').click();};
  $('rtarget-ok').type='button';$('rtarget-ok').onclick=next;$('rtarget-cancel').onclick=cancel;form.onsubmit=e=>{e.preventDefault();next();};
  labels.forEach((_,i)=>$(`rw-tab-${i}`).onclick=()=>{if(!busy&&i<step){step=i;paint();}});
  form.addEventListener('input',e=>{if(e.target.id==='rw-confirm'){paint();return;}invalidate();});form.addEventListener('change',e=>{if(e.target.id==='rw-confirm'){paint();return;}invalidate();if(['rw-destination','rw-existing','rw-new'].includes(e.target.id)&&state?.info){paths();procedureDatabases();}});
  $('rw-procedure').onchange=()=>{parameters();invalidate();};$('rw-load-procedures').onclick=loadProcedures;$('rw-procedure-db').onchange=()=>{state.procedures=[];$('rw-procedure').replaceChildren();$('rw-parameters').replaceChildren();invalidate();};
  for(const field of ['data','log','safety'])$(`rw-browse-${field}`).onclick=()=>browse(`rw-${field}`);
  $('rw-drive').onchange=()=>browse(state.browseField,$('rw-drive').value);$('rw-parent').onclick=()=>{const path=state.browserPath.replace(/[\\/]+$/,'');browse(state.browseField,path.length<=3?path+'\\':path.slice(0,Math.max(path.lastIndexOf('\\'),path.lastIndexOf('/'))+1));};$('rw-use-folder').onclick=()=>{$(state.browseField).value=state.browserPath;$('rw-browser').hidden=true;invalidate();};$('rw-close-browser').onclick=()=>{$('rw-browser').hidden=true;};
  window.addEventListener('pbsgui-signed-in',cancel);
 });
})();
