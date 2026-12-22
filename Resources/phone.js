'use strict';
const $=id=>document.getElementById(id);
const dictionaries=/*ONZY_TRANSLATIONS*/{};
let strings={},tab='tasks',thread='',folder='',state=null,connected=false,changing=false,sending=false,rev=0,timer,etag='',pageKey='',notice='',lastSend;
const drafts=new Map(),tabs=[...$('tabs').querySelectorAll('button')];
function uiText(key){return strings[key]||key}
function el(tag,cls,text){const e=document.createElement(tag);if(cls)e.className=cls;if(text!=null)e.textContent=text;return e}
function label(id,text){$(id).setAttribute('aria-label',text);$(id).title=text}
function amount(n){return Number(n||0).toLocaleString(document.documentElement.lang)}
function applyLanguage(code){
  document.documentElement.lang=code;strings=dictionaries[code]||{};
  $('scriptSearch').placeholder=uiText('Hledat skript');
  label('scriptSearch',$('scriptSearch').placeholder);
  $('recent').textContent=uiText('Úkoly');
  $('query').placeholder=uiText('Hledat v historii');
  label('query',$('query').placeholder);
  const names=[uiText('Chaty'),uiText('Modely'),uiText('Prompty'),uiText('Průběh'),uiText('Bible'),uiText('Skripty')];
  tabs.forEach((b,i)=>b.querySelector('span').textContent=names[i]);
  $('modelsTitle').textContent=names[1];$('promptsTitle').textContent=names[2];$('scriptsTitle').textContent=names[5];
  $('flowTitle').textContent=names[3];$('bibleTitle').textContent=names[4];
  $('period').options[0].textContent=uiText('Dnes');$('period').options[1].textContent=uiText('Měsíc');
  label('period',uiText('Spotřeba tokenů'));label('back',uiText('Zpět na úkoly'));
  $('back').querySelector('span').textContent=uiText('Zpět na úkoly');
  label('model',uiText('Effort pro další úlohu'));label('new',uiText('Nový úkol'));
  label('text',uiText('Zadání'));label('send',uiText('Odeslat'));label('stop',uiText('Zastavit'));
  label('folder',uiText('Složky'));label('rulesText',uiText('Pravidla projektu'));
  $('priorityTitle').textContent=uiText('Řídicí model');
  $('parallel').nextElementSibling.textContent=uiText('Souběžně');
  $('rulesHint').textContent=uiText('Každý řádek je jedno pravidlo pro další zprávy v tomto projektu.');
  $('contextTitle').textContent=uiText('Kontext chatu');
  $('skip').nextElementSibling.textContent=uiText('Vynechat jednou');
  $('save').textContent=uiText('Uložit');$('reload').textContent=uiText('Načíst znovu');
  $('logout').textContent=uiText('Odpojit telefon');
  $('gate').textContent=uiText('Připravuji…');
  pageKey='';
}
applyLanguage(document.documentElement.lang);
function message(text){
  notice=text;$('notice').hidden=!text;$('notice').textContent=text;
}
function showConnection(ok){
  connected=ok;$('shell').classList.toggle('online',ok);
  $('connection').textContent=ok?state.network:uiText('Odpojeno');
  $('host').textContent=location.host;
  controls();
}
async function call(path,body,tag){
  const stop=new AbortController(),t=setTimeout(()=>stop.abort(),12000),headers={'X-OnZy':'1'};
  if(tag)headers['If-None-Match']=tag;
  if(body)headers['Content-Type']='application/json';
  try{
    const r=await fetch(path,{method:body?'POST':'GET',headers,body:body?JSON.stringify(body):undefined,signal:stop.signal,credentials:'same-origin',cache:'no-store',redirect:'error'});
    const data=r.status===304?null:await r.json().catch(()=>null);
    if(r.status===401){unpair();throw new Error('401')}
    if(!r.ok&&r.status!==304)throw new Error(data?.error||uiText('Počítač neodpovídá. Zkontrolujte Wi-Fi nebo ZeroTier.'));
    return {data,tag:r.headers.get('ETag')||''};
  }finally{clearTimeout(t)}
}
function warn(e){
  if(e.message!=='401')message(e instanceof TypeError||e.name==='AbortError'?uiText('Počítač neodpovídá. Zkontrolujte Wi-Fi nebo ZeroTier.'):e.message);
}
let revoked=false;
function unpair(){
  ++rev;clearTimeout(timer);revoked=true;state=null;showConnection(false);message('');
  $('scriptSearch').value='';
  tabs.forEach(b=>$(b.dataset.tab).hidden=true);
  for(const name of ['connectionMenu','foot','model','new'])$(name).hidden=true;
  for(const name of ['chat','templates','scriptItems','inventory','timeline','list','diagram','folder','projectName','contextPoints'])$(name).replaceChildren();
  $('query').value='';
  $('gate').hidden=false;
  $('gate').textContent=uiText('Telefon není spárovaný. V OnZy na počítači klepněte nahoře na telefon a naskenujte QR kód.');
  $('text').value='';$('rulesText').value='';drafts.clear();rules=null;lastSend=null;
}
$('link').onclick=()=>{if(state)$('connectionMenu').hidden=!$('connectionMenu').hidden;else if(!revoked)poll()};
$('logout').onclick=async()=>{if(confirm(uiText('Ukončit párování s tímto počítačem?'))){
  try{await call('/logout',{});unpair()}catch(e){warn(e)}
}};
function controls(){
  const active=state?.runs?.find(r=>r.state==='running');
  const obstacle=state?.obstacle||'',lock=!connected||sending||changing;
  $('send').hidden=!!active;$('stop').hidden=!active;$('stop').disabled=lock;
  $('send').disabled=lock||!!obstacle||!$('text').value.trim();
  $('model').disabled=lock;$('new').disabled=sending;
  $('folder').disabled=!!thread||lock;$('parallel').disabled=sending;
  $('why').textContent=active?uiText('Běží'):obstacle||($('parallel').checked?uiText('Souběžně · Jen tato zpráva bez historie'):uiText('Aplikace a modely mohou dělat chyby.'));
  $('rulesText').disabled=!rules||rules.folder!==folder||changing;
  $('save').disabled=lock||$('rulesText').disabled||$('rulesText').value===rules?.text;
  $('length').textContent=Array.from($('rulesText').value).length+' / '+(rules?.limit||4096);
  $('reload').disabled=lock;
  for(const b of document.querySelectorAll('#priority button,#inventory button'))b.disabled=lock;
}
function resize(){const t=$('text');t.style.height='auto';t.style.height=t.scrollHeight+'px'}
$('text').oninput=()=>{resize();controls()};
$('rulesText').oninput=controls;$('parallel').onchange=controls;
function projectName(id){return state?.folders.find(f=>f.id===id)?.name||uiText('Bez složky')}
function draftKey(){return thread?'t/'+thread:'f/'+folder}
function dirty(){return rules&&$('rulesText').value!==rules.text}
function canMove(){return !sending&&!changing&&(!dirty()||confirm(uiText('Zahodit neuložené změny?')))}
function switchChat(next,scope){
  if(!canMove()){ $('folder').value=folder;return }
  drafts.set(draftKey(),$('text').value);thread=next;folder=scope;rules=null;lastSend=null;
  $('contextPoints').replaceChildren();$('contextNotice').textContent='';
  $('text').value=drafts.get(draftKey())||'';$('skip').checked=false;$('parallel').checked=false;
  $('folder').value=folder;$('chat').replaceChildren();$('query').value='';
  if(state){delete state.runs;delete state.title}
  etag='';pageKey='';message('');showTab('tasks');poll();
}
$('new').onclick=()=>{switchChat('',folder);$('text').focus()};
$('back').onclick=()=>switchChat('','');
$('folder').onchange=()=>switchChat('',$('folder').value);
$('query').oninput=()=>renderList();
$('period').onchange=()=>renderModels();
function showTab(next){
  tab=next;$('connectionMenu').hidden=true;$('main').scrollTop=0;pageKey='';
  for(const b of tabs){
    const selected=b.dataset.tab===tab;
    $(b.dataset.tab).hidden=!selected;
    if(selected)b.setAttribute('aria-current','page');else b.removeAttribute('aria-current');
  }
  $('composer').hidden=tab!=='tasks';
  paint();
  if(tab==='prompts'||tab==='scripts')loadPrompts();
  if(tab==='rules'&&!dirty())loadRules();
  if(tab==='tasks')resize();
}
tabs.forEach(b=>b.onclick=()=>showTab(b.dataset.tab));
function renderList(){
  const q=$('query').value.trim().toLocaleLowerCase();
  const matches=state.threads.filter(t=>(!folder||t.folder===folder)&&
    (t.title+' '+projectName(t.folder)).toLocaleLowerCase().includes(q));
  $('list').replaceChildren(...matches.map(t=>{
    const b=el('button','row'),box=el('div','grow');
    box.append(el('span','taskTitle',t.title));
    if(t.folder)box.append(el('small','',projectName(t.folder)));
    b.append(box,t.running?el('span','pending',uiText('Běží')):el('span','arrow','›'));
    b.onclick=()=>switchChat(t.id,t.folder);return b
  }));
  if(!matches.length)$('list').append(el('p','hint',q?uiText('Žádné výsledky'):uiText('Zatím tu není žádný úkol. Napište první.')));
}
function inline(parent,text){for(const part of text.split(/(\*\*[^*]+\*\*|`[^`]+`)/)){
  if(/^\*\*.+\*\*$/.test(part))parent.append(el('strong','',part.slice(2,-2)));else if(/^`.+`$/.test(part))parent.append(el('code','',part.slice(1,-1)));else parent.append(part)}}
function answer(text){const box=el('div','answer');let list=null,code=null,para=null;
  for(const line of text.split('\n')){
    if(/^\s*```/.test(line)){if(code)code=null;else{const pre=el('pre');code=el('code');pre.append(code);box.append(pre)}list=para=null;continue}
    if(code){code.append(line+'\n');continue}
    const h=line.match(/^#{1,6}\s+(.*)/),li=line.match(/^\s*(?:[-*•]|\d+\.)\s+(.*)/);
    if(h){const e=el('h2');inline(e,h[1]);box.append(e);list=para=null}
    else if(li){if(!list){list=el('ul');box.append(list)}const e=el('li');inline(e,li[1]);list.append(e);para=null}
    else if(!line.trim()){list=para=null}
    else{if(para)para.append(el('br'));else{para=el('p');box.append(para)}inline(para,line);list=null}}
  return box}
const marks={done:'✓',running:'●',failed:'!',waiting:'○',cancelled:'–'};
function showRun(run){const box=el('section','run');box.append(el('div','mine',run.task));
  if(run.state!=='done'){const ul=el('ul','steps');for(const s of run.steps){const li=el('li',s.state);li.append(el('b','',marks[s.state]||''),el('span','',s.title+(s.model?' ('+s.model+')':'')));ul.append(li)}
    if(run.state==='running'&&!run.steps.length)ul.append(el('li','running',uiText('Připravuji…')));box.append(ul)}
  if(run.error)box.append(el('p','bad',run.error));if(run.state==='cancelled')box.append(el('p','note',uiText('Úkol byl zastaven.')));
  if(run.result)box.append(answer(run.result));if(run.changes)box.append(el('p','note',uiText('Změněné soubory: ')+run.changes));return box}

function showContext(points=[]){
  const list=$('contextPoints'),off=$('parallel').checked;
  $('contextNotice').textContent=off?uiText('V tomto režimu se historie nepředává.'):points.length?'':uiText('Zatím bez kontextu.');
  $('contextNotice').hidden=!$('contextNotice').textContent;
  list.replaceChildren();
  if(off)return;
  for(const point of points){
    const li=el('li'),b=el('button');
    const compact=(text,n)=>{
      const chars=Array.from(text.trim().replace(/\s+/g,' '));
      return chars.slice(0,n).join('')+(chars.length>n?'…':'');
    };
    const update=open=>{
      b.setAttribute('aria-expanded',String(open));
      b.replaceChildren(el('span','',open?point.task:compact(point.task,130)));
      if(point.answer){
        const reply=el('small');
        inline(reply,open?point.answer:compact(point.answer,100));b.append(reply);
      }
    };
    update(false);b.onclick=()=>update(b.getAttribute('aria-expanded')!=='true');
    li.append(b);list.append(li);
  }
  list.scrollTop=list.scrollHeight;
}
let rules=null,readVersion=0;
async function loadRules(){
  const target=folder,chat=thread,mine=++readVersion;
  if(rules?.folder!==target){rules=null;$('rulesText').value='';controls()}
  try{
    const {data}=await call('/bible',{folder:target,thread:chat});
    if(revoked||target!==folder||chat!==thread||mine!==readVersion||dirty())return;
    showContext(data.context);
    rules={folder:target,...data};$('rulesText').value=data.text;controls();
  }catch(e){if(mine===readVersion)warn(e)}
}
$('reload').onclick=()=>{
  if(canMove()){rules=null;message('');loadRules()}
};
$('save').onclick=async()=>{
  if(!rules||changing||!connected||rules.folder!==folder)return;
  ++readVersion;changing=true;controls();message('');
  try{
    const {data}=await call('/bible',{folder,before:rules.text,text:$('rulesText').value});
    if(!revoked){rules={folder,...data};$('rulesText').value=data.text;message(uiText('Uloženo'))}
  }catch(e){warn(e)}
  finally{changing=false;controls()}
};
function filterScripts(){
  const query=$('scriptSearch').value.trim().toLowerCase();
  for(const row of $('scriptItems').children)row.hidden=!row.textContent.toLowerCase().includes(query);
}
$('scriptSearch').oninput=filterScripts;
async function loadPrompts(){
  const language=document.documentElement.lang;
  try{
    const {data}=await call('/prompts');if(revoked||language!==document.documentElement.lang)return;
    $('scriptItems').replaceChildren();
    for(const entry of data.scripts||[]){
      const b=el('button','row'),box=el('div','grow',entry.title);
      box.append(el('small','',entry.hint));
      b.append(box,el('span','arrow','↗'));
      b.onclick=()=>{
        if(sending)return;
        const t=$('text');t.value=entry.title+': '+t.value;
        showTab('tasks');t.focus();controls();
      };
      $('scriptItems').append(b);
    }
    filterScripts();
    $('templates').replaceChildren();let group='',panel;
    for(const entry of data.prompts){
      if(group!==entry.group){group=entry.group;panel=el('div','panel');$('templates').append(el('h2','',group),panel)}
      const b=el('button','row'),box=el('div','grow',entry.title);
      if(entry.hint)box.append(el('small','',entry.hint));
      b.append(box,el('span','arrow','↗'));
      b.onclick=()=>{
        if(sending)return;
        const t=$('text');t.value=(t.value?t.value+'\n\n':'')+entry.text;
        showTab('tasks');t.focus();controls();
      };
      panel.append(b);
    }
  }catch(e){warn(e)}
}
function renderModels(){
  const screen=$('inventory'),monthly=$('period').value==='month';
  screen.replaceChildren();
  for(const b of $('priority').children)b.setAttribute('aria-pressed',String(state.priority===b.value));
  for(const [name,services] of [['Claude',['claude']],['ChatGPT',['chatgpt']],['Free',['gemini','groq','copilot']],['Local',['local']]]){
    const rows=state.models.filter(m=>services.includes(m.provider));
    if(!rows.length)continue;
    const panel=el('div','panel');screen.append(el('h2','',name),panel);
    for(const account of state.limits.filter(a=>services.includes(a.provider))){
      const line=el('div','limits');
      line.append(el('b','',[account.plan||account.provider,account.index>1?'#'+account.index:''].join(' ')));
      for(const win of account.windows){
        const date=new Date(win.reset*1000),bar=el('progress');bar.max=100;bar.value=win.used;
        line.append(el('div','',[win.label,win.family,amount(win.used)+'%',win.reset>0?date.toLocaleString(document.documentElement.lang,{day:'numeric',month:'short',hour:'2-digit',minute:'2-digit'}):''].filter(Boolean).join(' · ')),bar);
      }
      panel.append(line);
    }
    for(const m of rows){
      const b=el('button','row');b.style.setProperty('--accent',m.color);
      const identity=el('span','grow');identity.append(el('span','',(m.leader?'★ ':'')+m.label));
      if(m.specialty)identity.append(el('small','specialty',m.specialty));
      if(m.held)identity.append(el('small','',(new Date(m.held*1000)).toLocaleString(document.documentElement.lang)));
      b.setAttribute('aria-pressed',String(m.selected));
      b.append(el('span','dot'+(m.active?' lit':'')),identity,
        el('span','tokens',(m.estimate?'≈':'')+amount(monthly?m.monthly:m.tokens)),m.specialty?el('span','modelSwitch'):el('span','tick',m.selected?'✓':''));
      b.onclick=()=>{
        const paid=!m.selected&&['claude','chatgpt','copilot'].includes(m.provider);
        if(paid&&!confirm(m.label+' · '+uiText('Tento model může čerpat předplatné.')))return;
        change('/options',{provider:m.provider,id:m.id,selected:!m.selected,effort:state.model,confirm:paid});
      };
      panel.append(b);
    }
  }
  if(!screen.childElementCount)screen.append(el('p','hint',uiText('Vyberte jiný režim nebo zapněte model v OnZy na počítači.')));
  else screen.append(el('p','note',uiText('Spotřeba tokenů')));
}
function svg(tag,props,text){
  const node=document.createElementNS('http://www.w3.org/2000/svg',tag);
  for(const [key,value] of Object.entries(props))node.setAttribute(key,value);
  if(text!=null)node.textContent=text;
  return node;
}
function drawFlow(){
  const view=state.flow;const graph=$('diagram');graph.replaceChildren();$('timeline').replaceChildren();
  $('clock').textContent='';
  if(!view?.events.length){graph.append(el('p','hint',uiText('Tady uvidíte, jak si modely předávají práci.')));return}
  const stage=svg('svg',{viewBox:'0 0 340 275','aria-hidden':'true'});
  graph.classList.toggle('still',!view.running||!state.motion);
  const lead=view.events.find(e=>e.kind==='plan'&&e.name);
  const primary=view.color||lead?.color||'var(--blue)';
  const running=view.events.filter(e=>e.state==='running');
  const work=view.events.filter(e=>!['plan','review'].includes(e.kind));
  const recent=work.slice(work.some(e=>e.kind==='script')?-6:-3);
  // Fast scripts can finish between phone refreshes. Keep their results
  // visible alongside their running peers and during the final review.
  const active=running.filter(e=>e.kind!=='review');
  const peers=recent.filter(e=>e.kind==='script'&&e.state!=='waiting'&&
    !active.includes(e)&&active.some(a=>a.batch===e.batch));
  const nodes=active.length?work.filter(e=>active.includes(e)||peers.includes(e)).concat(active.filter(e=>!work.includes(e))):recent.length?recent:view.events.slice(-1);
  const scripts=nodes.filter(e=>e.kind==='script'),others=nodes.filter(e=>e.kind!=='script');
  const columns=scripts.length>0;
  const extra=columns?(Math.max(scripts.length,others.length)-1)*84:0;
  if(extra)stage.setAttribute('viewBox','0 0 340 '+(275+extra));
  function node(x,y,color,name,label,moving){
    stage.append(svg('circle',{cx:x,cy:y,r:19,fill:'var(--panel)',stroke:color,'stroke-width':1.4}));
    if(moving)stage.append(svg('circle',{cx:x,cy:y,r:23,stroke:color,class:'node'}));
    stage.append(svg('text',{x,y:y+4,'text-anchor':'middle'},label),
        svg('text',{x,y:y+38,'text-anchor':'middle'},name.length>14?name.slice(0,13)+'…':name));
  }
  (columns?nodes:nodes.slice(0,3)).forEach((item,i)=>{
    const script=item.kind==='script';
    const x=columns?(script?254:86):(i+.5)*340/Math.min(3,nodes.length),color=item.color||'var(--blue)';
    const y=126+(columns?(script?scripts:others).indexOf(item)*84:0);
    const side=script?316:24;
    const wire=extra?'M170 71 Q'+side+' 78 '+side+' '+(y-42)+' Q'+side+' '+(y-24)+' '+x+' '+(y-21)+' M'+x+' '+(y+45)+' Q'+side+' '+(y+45)+' '+side+' '+(y+52)+' Q'+side+' '+(191+extra)+' 170 '+(207+extra):'M170 71 C170 88 '+x+' 78 '+x+' 105 M'+x+' 171 C'+x+' 192 170 183 170 207';
    stage.append(svg('path',{d:wire,stroke:color,'stroke-width':4,opacity:.23}));
    if(item.state==='running')stage.append(svg('path',{d:wire,stroke:color,class:'beam'}));
    node(x,y,color,item.name||item.title,script?'</>':item.kind==='tool'?'↗':item.kind==='review'?'✓':String(i+1),item.state==='running');
  });
  node(170,26,primary,view.leader||lead?.name||uiText('Řídicí model'),'★',view.running);
  const result=view.events.at(-1);
  node(170,230+extra,view.running?'var(--soft)':primary,view.running?uiText('Běží'):uiText('Výsledek'),view.running?'…':marks[result.state]||'–',false);
  graph.append(stage);
  for(const e of view.events){
    const row=el('div','step '+e.state);
    row.append(el('span','dot'),el('span','',e.title),el('small','',e.name),el('span','',marks[e.state]||'–'));
    row.style.setProperty('--accent',e.color||'var(--blue)');$('timeline').append(row);
  }
}
function paint(){
  if(!state)return;
  $('model').value=state.model;$('model').options[0].textContent=state.paid?uiText('Free · předplatné'):'Free';
  $('projectName').textContent=projectName(folder);
  $('text').placeholder=thread?uiText('Navažte další zprávou'):uiText('Nový úkol');
  const key=tab+JSON.stringify(tab==='models'?[state.models,state.priority,state.limits]:
    tab==='flow'?[state.flow?.events,state.flow?.leader,state.flow?.running,state.motion]:
    tab==='tasks'?[thread,folder,thread?state.runs:state.threads]:null);
  if(key!==pageKey){
    const first=!pageKey;pageKey=key;
    if(tab==='tasks'){
      $('detail').hidden=!thread;$('overview').hidden=!!thread;
      if(thread){
        const main=$('main'),atEnd=main.scrollHeight-main.clientHeight-main.scrollTop<80;
        $('chat').replaceChildren(...(state.runs||[]).map(showRun));
        if(first||atEnd)main.scrollTop=main.scrollHeight;
      }else renderList();
    }
    if(tab==='models')renderModels();
    if(tab==='flow')drawFlow();
  }
  if(tab==='flow'&&state.flow?.events.length){
    const t=state.flow.seconds;
    $('clock').textContent=Math.floor(t/60)+':'+String(t%60).padStart(2,'0');
  }
  controls();
}
let misses=0;
function render(data){
  const first=!state,langChanged=data.language!==document.documentElement.lang;
  const refreshContext=tab==='rules'&&!dirty()&&!changing&&
    (langChanged||JSON.stringify(state?.runs?.map(r=>[r.id,r.state]))!==JSON.stringify(data.runs?.map(r=>[r.id,r.state])));
  if(langChanged)applyLanguage(data.language);
  if(first||langChanged||JSON.stringify(state.folders)!==JSON.stringify(data.folders)){
    $('folder').replaceChildren(new Option(uiText('Bez složky'),''),
      ...data.folders.map(f=>new Option(f.name,f.id)));
  }
  state=data;
  if(thread&&!data.runs&&!dirty()){
    switchChat('','');return
  }
  if(thread&&data.folder!==folder&&!dirty()){folder=data.folder;rules=null;if(tab==='rules')loadRules()}
  else if(refreshContext)loadRules();
  $('folder').value=folder;
  $('gate').hidden=true;$('new').hidden=false;$('model').hidden=false;$('foot').hidden=false;
  if(first)showTab('tasks');else paint();
  if(langChanged&&(tab==='prompts'||tab==='scripts'))loadPrompts();
}
async function poll(){
  clearTimeout(timer);
  if(revoked||document.hidden)return;
  const mine=++rev;
  try{
    const r=await call('/state'+(thread?'?thread='+encodeURIComponent(thread):''),null,etag);
    if(mine!==rev||revoked)return;
    if(r.data){etag=r.tag;render(r.data)}
    if(misses){
      message('');
      if(tab==='prompts'||tab==='scripts')loadPrompts();
      if(tab==='rules'&&!dirty())loadRules();
    }
    misses=0;showConnection(true);
  }catch(e){
    if(mine!==rev||revoked)return;
    misses++;showConnection(false);warn(e);
  }
  if(!document.hidden&&!revoked&&mine===rev){
    const delay=misses?Math.min(30000,1000*2**Math.min(misses,5)):state?.obstacle?1300:6500;
    timer=setTimeout(poll,delay);
  }
}
async function change(path,data){
  if(changing||sending||!connected)return;
  changing=true;clearTimeout(timer);++rev;message('');controls();
  try{await call(path,data)}
  catch(e){warn(e)}
  finally{changing=false;etag='';poll()}
}
$('model').onchange=()=>change('/effort',{effort:$('model').value});
for(const b of $('priority').children)b.onclick=()=>change('/options',{priority:b.value});
$('stop').onclick=()=>change('/stop',{run:state.runs.find(r=>r.state==='running')?.id});
function requestId(){
  // getRandomValues is available on the local HTTP origin, unlike randomUUID.
  const bytes=crypto.getRandomValues(new Uint8Array(16));
  bytes[6]=(bytes[6]&15)|64;bytes[8]=(bytes[8]&63)|128;
  return Array.from(bytes,b=>b.toString(16).padStart(2,'0')).join('');
}
$('form').onsubmit=async e=>{
  e.preventDefault();
  const t=$('text'),text=t.value.trimStart().startsWith('/')?t.value.trimStart():t.value.trim();
  if(!text||sending||changing||!connected||state.obstacle)return;
  if(dirty()){showTab('rules');return}
  const data={text,thread,folder,parallel:$('parallel').checked,skip:$('skip').checked,effort:state.model};
  const signature=JSON.stringify(data);
  if(lastSend?.signature!==signature)lastSend={signature,id:requestId()};
  data.request=lastSend.id;
  sending=true;t.readOnly=true;clearTimeout(timer);++rev;message('');controls();
  try{
    const {data:result}=await call('/send',data);
    if(revoked)return;
    drafts.delete(draftKey());t.value='';lastSend=null;sending=false;
    switchChat(result.thread,folder);
  }catch(e){
    if(!revoked)message(e.name==='AbortError'||e instanceof TypeError?
      uiText('Počítač neodpovídá. Než zadání pošlete znovu, podívejte se, jestli už neběží.'):e.message);
  }finally{t.readOnly=false;sending=false;controls();if(lastSend)poll()}
};
document.addEventListener('visibilitychange',()=>{if(!document.hidden)poll();else clearTimeout(timer)});
window.addEventListener('online',poll);
window.addEventListener('pageshow',e=>{if(e.persisted)poll()});
window.addEventListener('beforeunload',e=>{if(dirty()||$('text').value.trim()){e.preventDefault();e.returnValue=''}});
(async()=>{
  const code=location.hash.slice(1);
  if(code){
    history.replaceState(null,'','/');
    try{await call('/pair',{code})}catch(e){warn(e)}
  }
  poll();
})();
