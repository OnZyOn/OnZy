/// The whole page for the phone. Everything from the Mac is added as text, never as HTML.
enum PhonePage {
    static let html = #"""
<!doctype html>
<html lang="cs"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="theme-color" content="#ffffff" media="(prefers-color-scheme:light)"><meta name="theme-color" content="#22221f" media="(prefers-color-scheme:dark)">
<meta name="apple-mobile-web-app-title" content="OnZy"><link rel="icon" href="/logo.png"><link rel="apple-touch-icon" href="/logo.png">
<title>OnZy</title>
<style>
:root{color-scheme:light dark;--canvas:#fff;--side:#f5f5f2;--raised:#f0f0ec;--line:#e0e0da;--ink:#1f1f1c;--on:#fff;--soft:#6a6a63;--bad:#b3261e;--run:#b4532a}
@media(prefers-color-scheme:dark){:root{--canvas:#22221f;--side:#1a1a18;--raised:#2f2f2b;--line:#3b3b36;--ink:#f1f1ec;--on:#1a1a18;--soft:#a3a39a;--bad:#ff8a80;--run:#e88a5f}}
*{box-sizing:border-box}[hidden]{display:none!important}
html,body{height:100%;margin:0}
body{display:flex;flex-direction:column;height:100dvh;background:var(--canvas);color:var(--ink);font:16px/1.5 -apple-system,system-ui,sans-serif;-webkit-text-size-adjust:100%}
button{font:inherit;color:inherit;background:none;border:0;padding:0;min-height:44px;min-width:44px;cursor:pointer}
button:focus-visible,textarea:focus-visible{outline:2px solid var(--run);outline-offset:2px}
header{display:flex;align-items:center;gap:4px;padding:max(6px,env(safe-area-inset-top)) 12px 6px;border-bottom:1px solid var(--line)}
header img{width:30px;height:30px;margin:7px;border-radius:7px}
h1{flex:1;min-width:0;margin:0;font-size:17px;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
#model{color:var(--soft);font-size:14px;white-space:nowrap}
main{flex:1;min-height:0;overflow-y:auto;overscroll-behavior:contain;padding:16px}
#list button{display:flex;align-items:center;gap:10px;width:100%;padding:12px 4px;text-align:left;border-bottom:1px solid var(--line)}
#list span{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
#list em{font-style:normal;font-size:14px;color:var(--run)}
.hint{color:var(--soft);margin:24px 0;text-align:center}
.mine{margin:0 0 14px auto;width:fit-content;max-width:86%;padding:10px 14px;border-radius:18px;background:var(--raised);white-space:pre-wrap;overflow-wrap:anywhere}
.run{margin-bottom:32px}
.steps{list-style:none;margin:0 0 14px;padding:0;color:var(--soft);font-size:15px}
.steps li{display:flex;gap:8px;padding:3px 0}.steps b{font-weight:400;width:1.2em;text-align:center;flex:none}
.steps .running{color:var(--run)}.steps .failed{color:var(--bad)}
.answer{overflow-wrap:anywhere}.answer p,.answer ul,.answer pre{margin:0 0 12px}.answer ul{padding-left:22px}
.answer h2{font-size:17px;margin:18px 0 8px}.answer pre{padding:10px 12px;border-radius:10px;background:var(--raised);overflow-x:auto;font-size:13px}
code{font-family:ui-monospace,Menlo,monospace;font-size:.88em}
.bad{color:var(--bad);white-space:pre-wrap;overflow-wrap:anywhere}.note{color:var(--soft);font-size:15px}
footer{padding:8px 12px max(10px,env(safe-area-inset-bottom));border-top:1px solid var(--line)}
#why{margin:2px 4px 8px;font-size:15px;color:var(--soft)}#why.bad{color:var(--bad)}
form{display:flex;align-items:flex-end;gap:8px}
textarea{flex:1;min-width:0;max-height:38dvh;padding:10px 14px;border:1px solid var(--line);border-radius:22px;background:var(--canvas);color:inherit;font:inherit;resize:none}
.act{padding:0 18px;border-radius:22px;background:var(--ink);color:var(--on);font-weight:600}.act:disabled{opacity:.35}
#stop{background:var(--bad);color:var(--canvas)}
</style></head><body>
<header><button id="back" aria-label="Zpět na úkoly" hidden>‹</button><img id="logo" src="/logo.png" alt=""><h1 id="title">OnZy</h1><span id="model"></span></header>
<main id="main"><div id="list"></div><div id="chat" hidden></div></main>
<footer id="foot" hidden><p id="why" role="status" hidden></p>
<form id="form"><textarea id="text" rows="1" placeholder="Nový úkol" aria-label="Zadání"></textarea><button class="act" id="send">Odeslat</button><button class="act" id="stop" type="button" hidden>Zastavit</button></form></footer>
<script>
const $=id=>document.getElementById(id);let thread=null,last='',active=null,obstacle='',busy=false,wait=1500,seq=0,flash='',timer;
function el(tag,cls,text){const e=document.createElement(tag);if(cls)e.className=cls;if(text!=null)e.textContent=text;return e}
async function call(path,body){
  const stop=new AbortController(),t=setTimeout(()=>stop.abort(),12000);
  try{const r=await fetch(path,{method:body?'POST':'GET',headers:{'X-OnZy':'1'},body:body?JSON.stringify(body):undefined,signal:stop.signal,credentials:'same-origin'});
    const data=await r.json().catch(()=>({}));return{status:r.status,data}}finally{clearTimeout(t)}}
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
    if(run.state==='running'&&!run.steps.length)ul.append(el('li','running','Připravuji…'));box.append(ul)}
  if(run.error)box.append(el('p','bad',run.error));if(run.state==='cancelled')box.append(el('p','note','Úkol byl zastaven.'));
  if(run.result)box.append(answer(run.result));if(run.changes)box.append(el('p','note','Změněné soubory: '+run.changes));return box}
function controls(){$('send').hidden=!!active;$('stop').hidden=!active;$('send').disabled=busy||!!obstacle||!$('text').value.trim();
  const why=flash||(active?'':obstacle);$('why').hidden=!why;$('why').textContent=why;$('why').className=flash?'bad':''}
function render(s){const text=JSON.stringify(s);if(text===last){controls();return}
  const main=$('main'),first=!last,atEnd=main.scrollHeight-main.scrollTop-main.clientHeight<80;last=text;
  $('foot').hidden=false;$('model').textContent=s.model;obstacle=s.obstacle||'';active=null;
  $('back').hidden=!thread;$('logo').hidden=!!thread;$('list').hidden=!!thread;$('chat').hidden=!thread;$('title').textContent=thread?s.title||'Úkol':'OnZy';
  $('text').placeholder=thread?'Navažte další zprávou':'Nový úkol';
  if(thread){if(!s.runs){open(null);return}$('chat').replaceChildren(...s.runs.map(showRun));active=(s.runs.find(r=>r.state==='running')||{}).id||null;if(first||atEnd)main.scrollTop=main.scrollHeight}
  else{$('list').replaceChildren(...s.threads.map(t=>{const b=el('button');b.append(el('span','',t.title));if(t.running)b.append(el('em','','Běží'));b.onclick=()=>open(t.id);return b}));
    if(!s.threads.length)$('list').append(el('p','hint','Zatím tu není žádný úkol. Napište první.'))}
  controls()}
function open(id){thread=id;last='';flash='';$('chat').replaceChildren();$('main').scrollTop=0;poll()}
function message(text){last='';thread=null;$('foot').hidden=true;$('back').hidden=true;$('logo').hidden=false;$('chat').hidden=true;$('list').hidden=false;$('model').textContent='';$('title').textContent='OnZy';$('list').replaceChildren(el('p','hint',text))}
async function poll(){clearTimeout(timer);const mine=++seq;
  try{const r=await call('/state'+(thread?'?thread='+thread:''));if(mine!==seq)return;
    if(r.status===401){message('Telefon není spárovaný. V OnZy na Macu klepněte nahoře na telefon a naskenujte QR kód.');return}
    if(r.status!==200)throw 0;if(flash.startsWith('Mac neodpovídá'))flash='';render(r.data)}
  catch(e){if(mine!==seq)return;flash='Mac neodpovídá. Zkontrolujte, že OnZy běží, Mac nespí a telefon je na stejné Wi-Fi.';if(last)controls();else message(flash)}
  if(!document.hidden)timer=setTimeout(poll,wait)}
$('back').onclick=()=>open(null);
$('text').oninput=()=>{const t=$('text');t.style.height='auto';t.style.height=t.scrollHeight+2+'px';flash='';controls()};
$('form').onsubmit=async e=>{e.preventDefault();const text=$('text').value.trim();if(!text||busy||obstacle)return;busy=true;flash='';controls();
  try{const r=await call('/send',{text,thread});if(r.status===200){$('text').value='';$('text').style.height='auto';busy=false;open(r.data.thread);return}flash=r.data.error||'Odeslání se nepovedlo.'}
  catch(e){flash='Mac neodpovídá. Než zadání pošlete znovu, podívejte se, jestli už neběží.'}busy=false;controls()};
$('stop').onclick=async()=>{const r=await call('/stop',{run:active}).catch(()=>({status:0,data:{}}));if(r.status!==200)flash=r.data.error||'Zastavení se nepovedlo.';poll()};
document.addEventListener('visibilitychange',()=>{if(!document.hidden)poll()});
(async()=>{const code=location.hash.slice(1);if(code){history.replaceState(null,'','/');
  try{const r=await call('/pair',{code});if(r.status!==200){const known=await call('/state');if(known.status!==200){message(r.data.error||'Spárování se nepovedlo.');return}}}
  catch(e){message('Mac neodpovídá. Zkontrolujte, že je telefon na stejné Wi-Fi, a naskenujte kód znovu.');return}}poll()})();
</script></body></html>
"""#
}
