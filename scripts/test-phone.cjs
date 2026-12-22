// Run via gui::mobile::tests::phone_browser with ONZY_OFFLINE=1.
// Only the disposable loopback fixture passes its one-time link on stdin.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium, webkit } = require('playwright');
const url = fs.readFileSync(0, 'utf8');
const lang = process.env.ONZY_TEST_LANGUAGE || 'en';
assert.equal(new URL(url).hostname, '127.0.0.1');
async function exercise(browser) {
  const context = await browser.newContext({
    viewport: {width:390,height:844}, hasTouch:true, isMobile:true,
    deviceScaleFactor:2, colorScheme:'dark',
  });
  const errors=[];
  const page=await context.newPage();
  page.setDefaultTimeout(5000);
  page.on('pageerror',error=>errors.push(error.message));
  const click = selector =>page.locator(selector).first().click();
  const wait = selector=>page.locator(selector).first().waitFor();
  const tab = name=>click('[data-tab='+name+']');
  async function shot(key) {
    if(process.env.ONZY_PHONE_SHOTS) {
      await page.screenshot({path:process.env.ONZY_PHONE_SHOTS+'/'+lang+'-'+key+'.png'});
    }
  }
  await page.goto(url);
  await wait('#foot');
  assert.equal(new URL(page.url()).hash,'');
  assert.equal(await page.locator('html').getAttribute('lang'),lang);
  assert.equal(await page.locator('#list .row').count(),2);
  assert.equal(await page.locator('#folder option').count(),2);
  await shot('tasks');
  await page.fill('#query','OnZy');
  assert.equal(await page.locator('#list .row').count(),1);
  await click('#list button');
  await wait('.answer');
  assert.equal(await page.locator('#folder').inputValue(),'folder1');
  await page.fill('#text','Příliš žluťoučký kůň');
  await tab('prompts');
  await wait('#templates .row');
  assert.equal(await page.locator('#templates .row').count(),10);
  await shot('prompts');
  await tab('scripts');
  await wait('#scriptItems .row');
  assert.ok(await page.locator('#scriptItems .row').count()>=150);
  await shot('scripts');
  await page.fill('#scriptSearch','/from-binary');
  assert.equal(await page.locator('#scriptItems .row:visible').count(),1);
  await page.fill('#scriptSearch','');
  await page.locator('#scriptItems button .grow:text-is("/words")').click();
  assert.equal(await page.locator('#text').inputValue(),'/words: Příliš žluťoučký kůň');
  await page.fill('#text','Příliš žluťoučký kůň');
  await tab('prompts');
  await page.locator('#templates button').nth(1).click();
  assert.match(await page.locator('#text').inputValue(),/^Příliš žluťoučký kůň\n\n./);
  await tab('rules');
  await page.waitForFunction(()=>!document.getElementById('rulesText').disabled);
  assert.match(await page.locator('#rulesText').inputValue(),/Přehledně/);
  const point=page.locator('#contextPoints button');
  assert.equal(await point.count(),1);
  assert.match(await point.textContent(),/OnZy · návrh aplikace/);
  assert.equal(await point.getAttribute('aria-expanded'),'false');
  await point.click();
  assert.equal(await point.getAttribute('aria-expanded'),'true');
  assert.doesNotMatch(await page.locator('#rulesText').inputValue(),/návrh aplikace/);
  await shot('rules');
  await page.fill('#rulesText','A\nB');
  await click('#save');
  await page.waitForFunction(()=>!document.getElementById('rulesText').disabled && document.getElementById('save').disabled);
  await tab('models');
  await click('#priority button[value=chatgpt]');
  await wait('#priority button[value=chatgpt][aria-pressed=true]');
  const claude=page.locator('#inventory button').filter({has:page.locator('.modelSwitch')});
  assert.equal(await claude.count(),3);
  assert.match(await claude.nth(0).innerText(),/Opus 5\.6/);
  assert.match(await claude.nth(1).innerText(),/Sonnet 5\.6/);
  assert.equal(await claude.nth(0).getAttribute('aria-pressed'),'false');
  assert.equal(await claude.nth(1).getAttribute('aria-pressed'),'true');
  await click('#priority button[value=claude]');
  await wait('#priority button[value=claude][aria-pressed=true]');
  page.once('dialog',d=>d.accept());
  await claude.nth(0).locator('.modelSwitch').click();
  await page.waitForFunction(()=>document.querySelector('#inventory button').getAttribute('aria-pressed')==='true');
  assert.match(await claude.first().innerText(),/★ Opus 5\.6/);
  await shot('models');
  await claude.first().click();
  await page.waitForFunction(()=>document.querySelector('#inventory button').getAttribute('aria-pressed')==='false');
  assert.match(await claude.nth(1).innerText(),/★ Sonnet 5\.6/);
  await click('#priority button[value=chatgpt]');
  await wait('#priority button[value=chatgpt][aria-pressed=true]');
  await page.selectOption('#model','Custom');
  await page.waitForFunction(()=>!document.getElementById('model').disabled);
  assert.equal(await page.locator('#inventory button[aria-pressed=true]').count(),0);
  await page.locator('#inventory button').last().click();
  await wait('#inventory button[aria-pressed=true]');
  assert.equal(await page.locator('#inventory button[aria-pressed=true]').count(),1);
  await tab('flow');
  await wait('#diagram svg');
  assert.equal(await page.locator('#diagram .beam').count(),4);
  for (const command of ['/words','/sum']) {
    const node=page.locator('#diagram svg').getByText(command,{exact:true});
    assert.ok(Number(await node.getAttribute('x'))>170);
  }
  assert.equal(await page.locator('#diagram circle[stroke="#ffd633"][r="19"]').count(),2);
  await shot('flow');
  for(const [width,height,colorScheme] of [[320,568,'light'],[390,844,'dark'],[430,932,'dark'],[844,390,'light']]){
    await page.setViewportSize({width,height});
    await page.emulateMedia({colorScheme,reducedMotion:'reduce'});
    for(const name of ['models','prompts','scripts','flow','rules','tasks']){
      await tab(name);
      const overflow=await page.evaluate(()=>['shell','main','tabs','composer'].filter(id=>{
        const el=document.getElementById(id);
        return el.scrollWidth>el.clientWidth+1;
      }));
      assert.deepEqual(overflow,[],name+' '+width+' '+overflow);
      if(name==='rules' && height>=568){
        const save=await page.locator('#save').boundingBox();
        const nav=await page.locator('#tabs').boundingBox();
        assert.ok(save.y+save.height<=nav.y,lang+' '+width+' save button behind tab bar');
      }
      const groups={
        models:['#modelsTitle,#period','#priority button'],
        flow:['#flowTitle,#clock'],
        rules:['#reload,#save'],
        tasks:['#folder,#context .check'],
      };
      for(const row of ['#link,#model,#new','#tabs button',...(groups[name]||[])]){
        const aligned=await page.locator(row).evaluateAll(nodes=>{
          const rects=nodes.map(node=>node.getBoundingClientRect());
          const center=rects[0].top+rects[0].height/2;
          return rects.length>1&&rects.every((r,i)=>r.width>0&&
            Math.abs(r.top+r.height/2-center)<1.5&&
            (!i||r.left>=rects[i-1].right-1));
        });
        assert.ok(aligned,lang+' '+width+' '+name+' misaligned: '+row);
      }
      if(width===320)await shot(name+'-narrow');
    }
  }
  await page.setViewportSize({width:390,height:844});
  const draft=await page.locator('#text').inputValue();
  await context.setOffline(true);
  await page.evaluate(()=>window.dispatchEvent(new Event('online')));
  await page.waitForFunction(()=>document.getElementById('model').disabled);
  await context.setOffline(false);
  await page.evaluate(()=>window.dispatchEvent(new Event('online')));
  await page.waitForFunction(()=>!document.getElementById('model').disabled);
  assert.equal(await page.locator('#text').inputValue(),draft);
  await page.fill('#text','');
  await page.reload();
  await wait('#foot');
  assert.equal(await page.locator('#model').inputValue(),'Custom');
  await click('#link');
  page.once('dialog',d=>d.accept());
  await click('#logout');
  await wait('#gate');
  assert.equal(await page.locator('#contextPoints li').count(),0);
  assert.equal(await page.locator('#foot').isHidden(),true);
  assert.deepEqual(errors,[]);
  console.log('Mobile UI OK',lang,'4 sizes, 6 tabs, reconnect, logout');
}
(async()=>{
  const browser=process.env.ONZY_WEBKIT ? await webkit.launch() :
    await chromium.launch({channel:process.env.ONZY_CHROME || 'chrome'});
  try {await exercise(browser)} finally {await browser.close()}
})().catch(err=>{console.error(err.message.replace(/#[\da-f-]{36}/ig,'#…'));process.exitCode=1});
