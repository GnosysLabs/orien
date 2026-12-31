import assert from 'node:assert/strict';
import { join } from 'node:path';

// Exercise the shipping phone shell and generated add-ons with a disposable
// Market. No device, app data, external resources or native wallet needed.
export async function mobile(browser, android, user, ids, send, proof) {
  const platform = android ? 'android' : 'iphone';
  const page = await browser.newPage({
    viewport: { width: android ? 360 : 390, height: android ? 760 : 844 },
    deviceScaleFactor: 1, isMobile: true, hasTouch: true, reducedMotion: 'reduce',
    userAgent: android ? 'Mozilla/5.0 (Linux; Android 14) Mobile Chrome/132' : 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile',
  });
  page.setDefaultTimeout(3500);
  const errors = [];
  page.on('pageerror', e => { errors.push(e.message); console.error(platform, e.message, e.stack?.slice(0,220)); });
  const origin = 'https://phone.invalid/';
  await page.route('**/*', route => {
    const url = route.request().url();
    const path = url.slice(origin.length);
    if (!url.startsWith(origin) || !/^(index\.html|v2-addons\.(js|css)|phone-scroll\.css|mark\.svg|fonts\/[\w.-]+|vendor\/[\w.-]+\.js)$/.test(path)) return route.abort();
    return route.fulfill({ path: join('../ui', path) });
  });
  await page.exposeFunction('fixture', async ({path, body}) => {
    if (/^\/(community\/(passport|members)|users\/)/.test(path)) return send({user, path:path.slice(1), body});
    if (path.startsWith('/community/people/')) return {status:200, data:{following:4, followers:8, posts:0}};
    return {status:200, data:{}};
  });
  await page.addInitScript(() => {
    const invoke = async (cmd, args) => {
      if (cmd === 'market_call') {
        const r = await window.fixture(args);
        if (r.status !== 200) throw r.data.error;
        return r.data;
      }
      throw 'offline';
    };
    window.__TAURI__ = {core:{invoke}, app:{onBackButtonPress: async fn => window.deviceBack = fn, getVersion:async () => 'test'},
      event:{listen:async () => () => {}}, window:{getCurrentWindow:() => ({})}};
  });
  await page.goto(origin+'index.html');
  const member = {id:ids[user], name:user, created:1780000000, badges:['verified']};
  await page.evaluate(member => {
    board.me = member;
    document.querySelectorAll('main > .screen').forEach(s => s.hidden = s.id !== 'home');
    $('me-menu').hidden = false;
    $('me-menu').style.cssText='left:12px;top:60px';
  },member);
  const snap = async name => { if (proof) await page.screenshot({path:join(proof,'phone-'+platform+'-'+name+'.png')}); };
  const small = new Map();
  const inspect = async () => {
    await page.evaluate(async () => { await Promise.allSettled(
      document.getAnimations().filter(a => a.effect?.getTiming().iterations !== Infinity && a.playState === 'running' &&
        a.effect?.target?.closest('#me-menu, #passport-host, #mp-swap')).map(a => a.finished)
    ); });
    const buttons = await page.locator('#passport-host, #me-passport, #nt-stamps, #sl-swap, #mp-swap, #sl-passport')
      .locator('button, input, textarea, select').evaluateAll(nodes => nodes.filter(n => n.getClientRects().length).map(n => {
        const {width, height} = n.getBoundingClientRect();
        return [n.tagName + ' ' + (n.getAttribute('aria-label') || n.classList[0] || n.id), width, height];
      }));
    for (const [key, w, h] of buttons) if (w < 43.99 || h < 43.99) small.set(key,[w,h].map(Math.floor));
  };
  async function checkActions(selector, names) {
    const actions = await page.locator(selector + ' .sl-act:visible').evaluateAll(buttons => buttons.map(b => {
      const {width, height} = b.getBoundingClientRect();
      return [b.getAttribute('aria-label'), b.textContent.trim(), width, height, getComputedStyle(b).backgroundImage];
    }));
    assert.deepEqual(actions.map(([name]) => name), names);
    for (const [, text, width, height, fill] of actions) {
      assert.equal(text, '');
      assert.ok(width === height && width >= 44);
      assert.match(fill, /gradient/);
      assert.equal(fill, actions[0][4]);
    }
  }
  const click = name => page.getByRole('button',{name,exact:true}).click();
  try {
    const grid = await page.locator('.shortcut-pages > .actions').evaluateAll(rows => rows.map(r => [...r.children].filter(c=>c.id!=='go-mine' && c.querySelector('.grid-label')).map(c=>c.id)));
    assert.equal(grid[0][7],'go-staking');
    assert.equal(grid[1][0],'go-crew');
    await inspect();
    await page.locator('#me-passport button').click();
    await page.locator('.reader .book').waitFor();
    await snap('passport');
    await inspect();
    await click('Cover');
    await inspect();
    await click('Open passport');
    await page.locator('.reader .book').waitFor();
    await click('Index');
    await page.locator('.reader nav').waitFor();
    await inspect();
    const sections = await page.locator('.reader nav .journal').allTextContents();
    assert.deepEqual(sections.slice(1,5).map(row => row.split(' · ')[0]),
      ['Life on Orien', 'Makers & Network', 'Encounters & Discoveries', 'Orienverse']);
    await page.locator('.reader nav .journal').filter({hasText:'Orienverse'}).click();
    await page.locator('.register').waitFor();
    assert.match(await page.locator('.turns').innerText(), /09 \//);
    await click('Next page');
    await page.locator('.paper[aria-label="Orienverse"]').waitFor();
    await click('Index');
    await page.getByRole('button',{name:/Life on Orien/}).click();
    await page.locator('.register').waitFor();
    await inspect();
    await snap('register');
    const sheet = page.locator('.stamp-sheet');
    const entry = page.locator('.register button').nth(1);
    assert.equal(await page.locator('.reader .detail, .stamp-sheet').count(), 0);
    await entry.tap();
    await sheet.waitFor();
    assert.equal(await sheet.locator('strong').innerText(), 'The Reply');
    assert.match(await sheet.innerText(), /How to earn/i);
    await inspect();
    await snap('stamp-details');
    await click('Enlarge stamp');
    await click('Close enlarged stamp');
    if (android) await page.evaluate(() => window.deviceBack());
    else await sheet.locator('.dismiss').tap();
    await sheet.waitFor({state:'detached'});
    assert.ok(await entry.evaluate(el => el === document.activeElement));
    await entry.tap();
    await page.locator('.stamp-overlay .scrim').tap({position:{x:80,y:24}});
    await sheet.waitFor({state:'detached'});
    await page.locator('.register').waitFor();
    // Exercise the actual animation as well as the reduced-motion path. A
    // register and its illustrated page used to differ by over 100px.
    await page.emulateMedia({reducedMotion:'no-preference'});
    await inspect(); // Let the sheet entrance finish after changing motion preferences.
    const geometry = () => page.locator('.reader .spread').evaluate(spread => {
      const {top, bottom, width} = spread.getBoundingClientRect();
      const tools = spread.closest('.reader').querySelector('.tools').getBoundingClientRect();
      return [top, bottom, width, tools.top];
    });
    const register = await geometry();
    for (const name of ['Next page', 'Previous page']) {
      await click(name);
      const covered = await page.locator('.reader .spread').evaluate(async spread => {
        const bounds = spread.getBoundingClientRect();
        const animations = spread.getAnimations({subtree:true});
        if (!animations.length) return false;
        while (animations.some(a => a.playState === 'running')) {
          const leaves = [...spread.children].map(paper => paper.getBoundingClientRect());
          if (leaves.some(r => Math.abs(r.top - bounds.top) > 1 || Math.abs(r.bottom - bounds.bottom) > 1)) return false;
          if (![.02, .5, .98].every(x => leaves.some(r => r.left <= bounds.left + x*bounds.width && r.right >= bounds.left + x*bounds.width))) return false;
          await new Promise(requestAnimationFrame);
        }
        return true;
      });
      assert.ok(covered, platform + ' turn must keep paper inside and across the binding');
      await inspect();
      assert.deepEqual(await geometry(), register, platform + ' navigation must stay put');
      if (name === 'Next page') await snap('collection');
    }
    await page.emulateMedia({reducedMotion:'reduce'});
    await page.setViewportSize({width:320,height:640});
    await inspect();
    await page.setViewportSize({width:android ? 360 : 390, height:android ? 760 : 844});
    await click('Previous page');
    await inspect();
    await page.locator('.reader .seal').first().tap();
    await sheet.waitFor();
    assert.equal(await sheet.locator('strong').innerText(), 'Linked wallet');
    await inspect();
    await snap('earned-details');
    await page.keyboard.press('Escape');
    await sheet.waitFor({state:'detached'});
    await click('My stamp');
    await page.locator('.studio').waitFor();
    await snap('studio');
    await inspect();
    await page.setViewportSize({width:320,height:640});
    await inspect();
    await page.setViewportSize({width:android ? 360 : 390, height:android ? 760 : 844});
    await click('Cancel');
    const invitation = await send({ user:'Robin', path:'community/passport', body:{
      action:'send', to:ids[user], design:{picture:'Fox', shape:'Arch', ink:'Plum', country:'US', motto:'Hello'}, note:'', publish:true,
    }});
    assert.equal(invitation.status, 200);
    await click('Swap');
    const review = page.getByRole('button', { name:'Review request' });
    await review.waitFor();
    await inspect();
    assert.ok(await review.evaluate(b => parseFloat(getComputedStyle(b).borderLeftWidth) >= 1));
    await snap('review');
    await review.tap();
    await click('All requests');
    await page.locator('.exchange input').first().fill('Sag');
    await page.locator('.matches').waitFor();
    await inspect();
    await page.locator('.matches').getByText('Sage').first().click();
    await page.getByRole('button',{name:'Send request'}).waitFor();
    await snap('swap');
    await inspect();
    await click('Send request');
    await page.getByRole('button',{name:'Withdraw request'}).waitFor();
    await click('Withdraw request');
    await page.getByText('Request withdrawn.').waitFor();
    await click('Close swap');
    await click('Close passport');
    await page.evaluate(member => {
      showSeller({account:{...member, name:'LongProfileName12345', banner:'sample', bio:'Long bio '.repeat(20)}, wallets:[]});
      $('sl-effect').style.background = 'linear-gradient(140deg,#004649,#8e4ead)';
      $('sl-hero').classList.add('banner');
      $('sl-collect-tab').hidden = false;
      $('sl-follow').hidden = false;
      $('sl-filter').querySelector('button').textContent = 'Veröffentlichungen';
    }, {id:ids.Sage, name:'Sage'});
    await page.setViewportSize({width:320,height:640});
    assert.equal(await page.locator('#seller').evaluate(el=>el.scrollWidth-el.clientWidth),0);
    await page.setViewportSize({width:android ? 360 : 390, height:android ? 760 : 844});
    await page.evaluate(id => {
      showSeller({account:{id, name:'Sage', banner:'sample', bio:'Exploring the Orienverse.',
        passportPages:{awards:{words:null,clock:null,signature:null,local:null},received:Array.from({length:10}, (_, i) => ({
          day:1798713000, stamp:{name:'Guest'+i, design:{picture:'Rabbit',shape:'Arch',ink:'Plum',country:'US',motto:'Hello'}},
        }))},
        passportStamp:{picture:'Rabbit',shape:'Arch',ink:'Plum',country:'US',motto:'Follow the White Rabbit'}}, wallets:[]});
      $('sl-effect').style.background = 'linear-gradient(140deg,#004649,#8e4ead)';
      $('sl-follow').hidden = false;
      $('sl-filter').querySelector('button').textContent = 'Posts';
    }, ids.Sage);
    assert.ok(await page.evaluate(() => +getComputedStyle($('sl-face')).zIndex > +getComputedStyle($('sl-effect')).zIndex));
    await checkActions('#sl-actions', ['Gift', 'Message', 'Swap stamps']);
    await snap('profile');
    assert.equal(await page.locator('#seller').evaluate(el=>el.scrollWidth-el.clientWidth),0);
    await page.locator('#sl-about-tab').click();
    await page.locator('#sl-passport button').scrollIntoViewIfNeeded();
    await snap('cover');
    await inspect();
    await page.locator('#sl-passport button').click();
    await page.locator('.reader .book').waitFor();
    assert.equal(await page.locator('.reader .actions').count(),0);
    assert.equal(await page.locator('.reader .document .rosette').count(),1);
    assert.match(await page.locator('.reader .document .personal svg[role="img"]').getAttribute('aria-label'), /Sage.*Rabbit.*FOLLOW THE WHITE RABBIT/);
    await snap('visitor-identity');
    await click('Index');
    const publicSections = await page.locator('nav .journal').allTextContents();
    assert.equal(publicSections.filter(text => text.includes('1 / 9')).length, 4);
    await page.locator('nav .journal').filter({hasText:'Personal swaps'}).click();
    await page.locator('.paper .seal[aria-label="Guest0"]').waitFor();
    assert.equal(await page.locator('.paper .seal').count(),9);
    await click('Next page');
    await page.locator('.paper .seal[aria-label="Guest9"]').tap();
    await sheet.waitFor();
    assert.equal(await sheet.locator('.hand').count(),0);
    await sheet.locator('.date').waitFor();
    await page.keyboard.press('Escape');
    await sheet.waitFor({state:'detached'});
    await click('Index');
    await page.locator('nav .journal').filter({hasText:'Life on Orien'}).click();
    await click('Next page');
    await page.locator('.paper .seal').first().waitFor();
    await click('Close passport');
    await page.locator('#sl-swap button').click();
    await page.locator('.exchange').waitFor();
    assert.match(await page.locator('.pair .party').last().locator('svg[role="img"]').getAttribute('aria-label'), /Sage.*Rabbit/);
    if (android) await page.evaluate(() => window.deviceBack());
    else await click('Close swap');
    await page.locator('.exchange').waitFor({state:'detached'});
    await page.evaluate(id => {
      mp.who = {id, name:'Sage'}; mp.answer = {account:mp.who}; mp.sheet = true;
      mp.social = {following:0,followers:4,posts:3,you_follow:true};
      mpCard.hidden = false; mpCard.classList.add('sheet','on'); mpPaint();
    }, ids.Sage);
    await inspect();
    await checkActions('.mp-acts', ['Message', 'Swap stamps']);
    assert.deepEqual(await page.locator('.mp-counts .ui-chip').evaluateAll(items => items.map(el => el.offsetHeight)), [44,44,44]);
    await snap('mini-profile');
    await page.locator('#mp-swap button').click();
    await page.locator('.exchange').waitFor();
    await page.evaluate(() => { $('lock-veil').hidden = false; preparePassport(); });
    await page.locator('.exchange').waitFor({state:'detached'});
    // Unlock returns to the same member's profile. Their swap button must work again.
    await page.evaluate(() => { $('lock-veil').hidden = true; preparePassport(); });
    await page.locator('#sl-swap button').click();
    await page.locator('.exchange').waitFor();
    await page.evaluate(() => board.me = null);
    await page.locator('.exchange').waitFor({state:'detached'});
    assert.deepEqual(Object.fromEntries(small), {}, 'Passport controls below 44 × 44');
    assert.deepEqual(errors,[]);
    console.log('✓', platform, 'shortcuts, profile, Passport, swap, 44px targets, lock and sign-out');
  } catch (error) {
    await snap('failure');
    console.log(await page.evaluate(()=>[document.body.className,document.querySelector('#passport-host')?.innerText?.slice(0,170),document.querySelector('#me-menu')?.innerText]));
    throw error;
  } finally { await page.close(); }
}
