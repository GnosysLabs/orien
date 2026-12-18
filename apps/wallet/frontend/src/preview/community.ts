import { cursor, type CommunityClient, type CommunityRequest, type Face, type Notice, type Person,
  type Look, type Post, type Results, type Shop, type ShopOrder, type Slot, type Social, type SpotlightStatus } from '../services/community.ts';
import { RAYS_WALLET } from '../features/community/shopPay.ts';
import { items as catalog } from '../features/looks/looks.ts';
import { ogLink, ogPicture } from './og.ts';
import { dressSample, outfitNow, sampleEffects, sampleOrien, sampleOwned, stickerPack } from './wardrobe.ts';
import { PACK } from '../features/pets/stickers.ts';
import { squareGif, tallGif, wideGif } from './gif.ts';
import { sampleCrews } from './crew.ts';
import { sampleShouts } from './messages.ts';

// Synthetic accounts, photos and receipts. This module never imports the
// desktop entry and the standalone page still works under default-src 'none'.
export function sampleCommunity(
  share: (post: Post, message: string) => number,
  photos: string[] = [],
  mode: 'guest' | 'unverified' | 'verified' = 'verified',
): CommunityClient {
  const now = Math.floor(Date.now()/1000);
  let signedOut = false;
  const me: Person = { id: 1, name: 'rowan', verified: mode === 'verified', created: now - 3800000 };
  const names = ['mira', 'alex_m', 'river', 'jules', 'jonah', 'liam', 'lena'];
  const people: Person[] = names.map((name,i) => ({
    id:i+2, name, created:now - (190-i)*86400, tip_to:'sample-only-' + name,
    bio:['Weekend miner', 'Documenting my first month on Orien', 'I like long walks and short block times'][i],
    badges:i === 0 ? ['verified', 'streak'] : ['verified'],
  }));
  people[0]!.look = { name: 'name-aurora', font: 'font-orbitron', frame: 'frame-eclipse', bubble: 'bubble-sweep', emblem: 'sign-leo', effect: 'effect-starfall' };
  people[1]!.look = { name: 'name-neon-pink', font: 'font-pacifico', size: 'size-larger', frame: 'frame-halo', bubble: 'bubble-rainbow', emblem: 'sign-aquarius' };
  people[3]!.look = { name: 'name-lagoon', frame: 'frame-hexagon', bubble: 'bubble-lagoon' };
  people[4]!.look = { name: 'name-gold-leaf', font: 'font-cinzel', frame: 'frame-black-hole', bubble: 'bubble-galaxy', emblem: 'planet-saturn', effect: 'effect-aurora' };
  // Jules from the wallet's contacts (preview/payments.ts), so payments show a look too.
  people.push({ id: 31, name: 'jules_park', created: now - 120 * 86400, badges: ['verified'],
    look: { name: 'name-prism', frame: 'frame-orbit', emblem: 'sign-gemini', bubble: 'bubble-dawn' } });
  const all = [me, ...people];
  // The Rays shop: rowan owns a few things and wears them.
  let ready = 214;
  const owned = new Map<string, string | undefined>([['name-mint', undefined], ['frame-mint', undefined], ['sign-sagittarius', undefined], ['sign-pisces', 'mira'],
    ['wheel-jade', undefined], ['envelope-sakura', undefined],
    ...[...sampleOwned, ...sampleEffects].map(id => [id, undefined] as [string, undefined])]);
  if (stickerPack.owned) owned.set(PACK, undefined);
  // ?pet=egg: no Orien yet, so outfits show on a sample one.
  const orien = typeof location !== 'undefined' && new URLSearchParams(location.search).get('pet') === 'egg' ? null : sampleOrien;
  // Wearing it: you, or your Orien for an outfit. A send effect or sticker pack is kept, never worn.
  function put(slot: Slot, id: string | null) {
    if (slot === 'send') { if (id) sampleEffects.add(id); return; }
    if (slot === 'stickers') { if (id) stickerPack.owned = true; return; }
    if (dressSample(slot, id)) return;
    worn = { ...worn, [slot]: id };
    me.look = worn;
  }
  // The same as in the sample chats (preview/messages.ts).
  let worn: Look = { name: 'name-mint', frame: 'frame-mint', emblem: 'sign-sagittarius' };
  me.look = worn;
  const shop = (): Shop => ({
    items: catalog.map(i => ({ id: i.id, slot: i.slot, price: i.price, owned: owned.has(i.id), ...(owned.get(i.id) ? { gift_from: owned.get(i.id) } : {}) })),
    worn: Object.values(worn).some(Boolean) ? worn : null, balance: ready, on_hold: 0, free: false, eligible: mode === 'verified',
    outfit: outfitNow(), orien,
    // Main wallet and Savings are verified; Mining isn't, to show what that says.
    orn: { to: RAYS_WALLET ?? null, per_ray: '1', wallets: mode === 'verified' ? ['sample-main-only', 'sample-savings-only'] : [] },
  });
  // Orders paid in ORN: the sample network shows each payment on the second look.
  const orders = new Map<number, ShopOrder & { looks: number }>();
  // What everyone else owns: what they wear, and gifts given to them here.
  const given = new Map<number, Set<string>>(people.map(p => [p.id, new Set(Object.values(p.look ?? {}).filter((id): id is string => !!id))]));
  const bought: { id: number; item: string; rays: number; orn?: string | null; at: number; to?: Face | null; from?: Face | null }[] = [
    { id: 2, item: 'sign-pisces', rays: 0, at: now - 30 * 3600, from: { name: 'mira' } },
    { id: 1, item: 'name-mint', rays: 60, at: now - 52 * 3600 },
  ];
  // A cash out from before they ended, still in the history.
  const cashed: { id: number; at: number; rays: number; orn: string; status: string }[] = [{ id: 1, at: now - 6 * 86400, rays: 60, orn: '6', status: 'paid' }];
  // Super reactions sent (5 Rays each), newest first, as /me/rays lists them.
  const supers: { id: number; emoji: string; place: string; target: number; rays: number; at: number }[] = [
    { id: 2, emoji: '🔥', place: 'room', target: 12, rays: 5, at: now - 150 * 60 },
    { id: 1, emoji: '❤️', place: 'dm', target: 12, rays: 5, at: now - 20 * 3600 },
  ];
  const following = new Set<number>(mode === 'guest' ? [] : [2]);
  const blocked = new Set<number>();
  const pictures = new Map([...photos.map((url,i) => ['sky'+i, url] as const), [ogLink.image.name, ogPicture] as const]);
  if (photos.length) me.banner = 'sky' + (photos.length - 1);
  const payments: number[] = [];
  const miners = people.map((p,i) => ({ name:p.name, rank:i+1, mined:String((5900 - i*763)*1e9), streak:45-i*5 }));
  const tags = [{tag:'mining',posts:3},{tag:'sunrise',posts:2},{tag:'explorer',posts:1}];
  // As the server does: a notice names people by name and picture only.
  const face = ({ name, picture }: Person) => ({ name, picture });
  const notices: Notice[] = [
    {kind:'reply',post:98,time:now-120,people:[face(people[0]!)],unseen:true,text:'That’s a great milestone.'},
    {kind:'room_reply',message:16,time:now-240,people:[face(people[0]!)],unseen:true,text:'Nice. I’m going to try mine after work.'},
    {kind:'message',conversation:2,time:now-660,people:[face(people[0]!)],text:'Six works for me. See you there!'},
    {kind:'react',post:98,time:now-300,people:[face(people[1]!)],unseen:true,emojis:['☀️'],super:true},
    {kind:'room_react',message:13,time:now-900,people:[face(people[3]!)],emojis:['🔥'],super:true},
    {kind:'react',post:98,time:now-1800,people:people.slice(1,3).map(face),others:2,emojis:['❤️','🎉']},
    {kind:'follow',time:now-7200,people:[face(people[3]!)]},
    {kind:'network',post:88,time:now-90000,post_kind:'milestone'},
  ];
  let translation = true;
  let next = 200;
  let earned = 4;
  const make = (id: number, author: number, body: string, extra: Partial<Post> = {}): Post => ({
    id, kind:'post',body,created:now-(101-id)*460,author:all[author-1],mine:author===1 && mode !== 'guest',
    reactions:[], ...extra,
  });
  const first = make(100, 2, 'Seven days of mining without missing a checkpoint. Thanks for helping me set it up, @alex_m! #mining', {
    mentions:['alex_m'], replies:2, reposts:1, rays:4,
    reactions:[{emoji:'🔥',count:3,me:false,names:['jules','river','alex_m'],super:2,super_at:now - 5},{emoji:'👏',count:1,me:false,names:['liam']}],
  });
  const posts: Post[] = [
    // Feed pages run by id, so a newer sample still has the higher id.
    make(105,5,'ORN straight to the moon', {gif:squareGif, rays:2, created:now-240}),
    first,
    make(104,3,'Send this to anyone who wants to start mining https://orien.network/try/', {link:ogLink, created:now-700,
      reactions:[{emoji:'🚀',count:2,me:true,names:['river','rowan'],super:1,super_at:now - 600,super_me:true}]}),
    make(99,3,'Where do you check your mining rewards first?', {
      poll:{options:[{text:'Wallet activity',votes:6},{text:'Explorer',votes:3},{text:'Community',votes:2}],total:11,closed:false,ends:now+45000,voted:null},
    }),
    make(98,1,'My first ORN arrived at sunrise. #sunrise', {replies:1,rays:3,pictures:photos.length ? [{name:'sky0',width:640,height:359}] : [],
      reactions:[{emoji:'☀️',count:2,me:true,names:['alex_m','rowan'],super:2,super_at:now - 300,super_me:true},{emoji:'❤️',count:2,me:false,names:['alex_m','river']}]}),
    make(97,4,'The view from the other side of the world. #sunrise', {pictures:photos.length ? [{name:'sky1',width:640,height:640}] : []}),
    make(96,5,'Looking up a checkpoint? Try https://explorer.orien.network/ #explorer', {link:{url:'https://explorer.orien.network/',title:'Orien Explorer',description:'Browse checkpoints and validators.'}}),
    make(95,6,'A whole week! #mining', {quote:first}),
    make(94,7,'Buenos días a todos los mineros. #mining'),
    make(93,8,'What’s everyone working on this weekend?'),
    make(92,4,'Me waiting for the next checkpoint', {gif:tallGif}),
    make(91,6,'Mining rig at full speed', {gif:wideGif}),
  ];
  const replies: Post[] = [
    make(101,3,'Glad it worked! What was your longest streak before that?',{parent:100}),
    make(102,2,'Just under four days.',{parent:100,reply_to:101,created:now-80}),
    make(103,2,'That’s a great milestone.',{parent:98,created:now-120}),
  ];
  const stories: Post[] = [
    {id:90, kind:'record',data:{miners:184,before:165,epoch:4218}},
    {id:89, kind:'welcome',data:{miners:people.slice(0,3),count:3,from:4212,epoch:4218}},
    {id:88, kind:'milestone',data:{epoch:4217,orn:1},subject:me},
    {id:87, kind:'streak',data:{hours:168},subject:people[0]},
    {id:86, kind:'top_day',data:{miner:people[1],day:'2026-12-10',mined:'43000000000',total:'410000000000',miners:120}},
    {id:85, kind:'supply',data:{orn:1000000,share:1}},
    {id:84, kind:'validator',data:{seats:16}},
  ].map(p => ({...p,body:'',created:now-(91-p.id)*1500}));

  // Spotlight: two posts on top of People now (mira's and lena's), and one
  // of rowan's from yesterday in the Rays history.
  const spotlit = [
    { post: 93, account: 8, starts: now - 1200, ends: now + 6000 },
    { post: 100, account: 2, starts: now - 4080, ends: now + 3120 },
  ];
  const spotlights = [{ id: 1, post: 98, hours: 1, rays: 100, at: now - 26 * 3600 }];
  const clock = () => Math.floor(Date.now() / 1000);
  const lit = () => spotlit.filter(s => s.ends > clock()).sort((a, b) => b.starts - a.starts);
  function spotlightStatus(): SpotlightStatus {
    const on = lit();
    const mine = on.find(s => s.account === me.id);
    return {
      price: 100, hours: [1, 2, 3], max: 3, live: on.length,
      next_free: on.length >= 3 ? Math.min(...on.map(s => s.ends)) : null,
      mine: mine ? { post: mine.post, ends: mine.ends } : null, balance: ready, free: false,
      eligible: mode === 'verified', reason: mode === 'verified' ? null : 'verify a wallet to earn Rays',
    };
  }
  function shown(p: Face) { return !all.some(a => a.name === p.name && blocked.has(a.id)); }
  function social(id: number): Social {
    return {
      followers:id===1 ? 2 : 12 + Number(following.has(id)), following:id===1 ? following.size : 4,
      posts:posts.filter(p => p.author?.id === id).length, you_follow:following.has(id),
      known:{people:people.filter(p => p.id !== id && following.has(p.id) && shown(p)),count:1},
      similar:people.filter(p => p.id !== id && shown(p) && !following.has(p.id)).slice(0,2),
      photos:posts.filter(p => p.author?.id === id).flatMap(p => p.pictures ?? []),
    };
  }
  function find(id: number) {
    const p = [...posts, ...stories, ...replies].find(p => p.id === id && (!p.author || shown(p.author)));
    if (!p) throw 'not-found';
    return p;
  }
  const crews = sampleCrews(me, people, now);
  function result(r: CommunityRequest): unknown {
    switch (r.kind) {
      case 'crew': case 'crews': case 'crew_invite': case 'crew_start': case 'crew_join':
      case 'crew_edit': case 'crew_leave': case 'crew_member': return crews(r);
      case 'board': return {you:mode === 'guest' || signedOut ? null : {...me, social:social(1), stats:mode === 'verified' ? {rank:41,mined:'11250000000',streak:4} : null},board:{miners}};
      case 'feed': {
        const rows = (r.only === 'network' ? stories : posts).filter(p =>
          (!p.author || shown(p.author)) && (!r.before || cursor(p) < r.before) &&
          (!r.about || [p.author?.name,p.subject?.name,p.data?.miner?.name].includes(r.about)) &&
          (!r.tag || p.body.toLowerCase().includes('#'+r.tag)) &&
          (r.only !== 'following' || p.mine || following.has(p.author?.id ?? 0)));
        // As the Market does: For you's and People's first page also bring the spotlight.
        const top = (r.only === 'people' || r.only === 'foryou') && !r.before && !r.skip && !r.tag && !r.about
          ? {spotlight:lit().map(s => ({...find(s.post), spotlight:{starts:s.starts, ends:s.ends}}))} : {};
        const from = r.skip ?? 0;
        return {posts:rows.slice(from,from+4), more:rows.length>from+4, max:500, ...top};
      }
      case 'thread': return {post:find(r.id),replies:replies.filter(p => p.parent === r.id && shown(p.author!))};
      case 'tags': return {tags};
      case 'validators': return {validators:[]};
      case 'suggested': return {people:people.filter(p => !following.has(p.id) && shown(p)).slice(0,3)};
      case 'search': case 'members': {
        const term = r.term.toLowerCase().replace(/^[@#]/,'');
        const found = all.filter(p => shown(p) && p.name.includes(term));
        return {people:found,members:found,tags:tags.filter(t => t.tag.includes(term)),posts:posts.filter(p => shown(p.author!) && p.body.toLowerCase().includes(term))};
      }
      case 'profile': {
        const account = all.find(p => p.name.toLowerCase() === r.name.toLowerCase() && shown(p));
        if (!account) throw 'not-found';
        return {account,wallets:[],mining:miners.find(m => m.name === account.name)};
      }
      case 'social': return social(r.id);
      case 'list': return {people:people.filter(p => shown(p) && p.id !== r.id &&
        (r.id === 1 && r.which === 'following' ? following.has(p.id) : p.id < 4)).map(p => ({...p,you_follow:following.has(p.id)}))};
      case 'blocked': return {blocked:people.filter(p => blocked.has(p.id))};
      case 'block':
        if (r.block) { blocked.add(r.id); following.delete(r.id); } else blocked.delete(r.id);
        return {blocked:r.block};
      case 'notices': return {notices:notices.map(n => ({...n}))};
      case 'sign_out': signedOut = true; return {};
      case 'seen': notices.forEach(n => n.unseen=false); return {};
      case 'shop': return shop();
      case 'gift_for': return { owned: [...(given.get(r.id) ?? [])] };
      case 'buy': {
        const item = catalog.find(i => i.id === r.item);
        const theirs = r.to ? given.get(r.to) ?? new Set<string>() : undefined;
        if (!item) throw 'not-sold';
        if (theirs ? theirs.has(item.id) : owned.has(item.id)) throw theirs ? 'they-own' : 'you-own';
        // As the Market does: your own stickers need your own Orien.
        if (!theirs && item.slot === 'stickers' && !orien) throw 'pet-none';
        if (ready < item.price) throw 'short';
        ready -= item.price;
        if (theirs) given.set(r.to!, theirs.add(item.id));
        else { owned.set(item.id, undefined); put(item.slot, item.id); }
        bought.unshift({ id: bought.length + 1, item: item.id, rays: item.price, at: Math.floor(Date.now() / 1000),
          to: r.to ? all.find(p => p.id === r.to) : null });
        return shop();
      }
      case 'shop_order': {
        const picked = r.items.map(id => catalog.find(i => i.id === id));
        if (!picked.length || picked.some(i => !i)) throw 'not-sold';
        if (!shop().orn!.wallets.includes(r.from)) throw 'pay-wallet';
        const theirs = r.to ? given.get(r.to) ?? new Set<string>() : undefined;
        if (picked.some(i => theirs ? theirs.has(i!.id) : owned.has(i!.id))) throw theirs ? 'they-own' : 'you-own';
        const old = [...orders.values()].find(o => o.from === r.from && o.seq === r.seq && o.status === 'waiting');
        const total = picked.reduce((sum, i) => sum + i!.price, 0);
        const person = r.to ? all.find(p => p.id === r.to) : undefined;
        const order = {
          id: old?.id ?? orders.size + 1, items: r.items, given: [], to: person ? { id: person.id, name: person.name } : null,
          from: r.from, seq: r.seq, pay_to: RAYS_WALLET ?? null, amount: String(total * 1e9), orn: String(total),
          status: 'waiting' as const, paid: null, refund: null, looks: 0,
        };
        orders.set(order.id, order);
        return { order };
      }
      case 'shop_paid': {
        const order = orders.get(r.id);
        if (!order) throw 'not-found';
        if (order.status === 'waiting' && ++order.looks >= 2) {
          const theirs = order.to ? given.get(order.to.id) ?? new Set<string>() : undefined;
          for (const id of order.items) {
            const item = catalog.find(i => i.id === id)!;
            if (theirs) given.set(order.to!.id, theirs.add(id));
            else { owned.set(id, undefined); put(item.slot, id); }
            bought.unshift({ id: bought.length + 1, item: id, rays: 0, orn: String(item.price), at: Math.floor(Date.now() / 1000),
              to: order.to ? all.find(p => p.id === order.to!.id) : null });
          }
          Object.assign(order, { status: 'done', given: order.items, paid: order.orn });
        }
        const { looks: _, ...shown } = order;
        return { order: shown, shop: shop() };
      }
      case 'spotlight': return spotlightStatus();
      case 'spotlight_buy': {
        let p: Post;
        try { p = find(r.post); } catch { throw 'spotlight-gone'; }
        if (!p.mine || p.author?.id !== me.id) throw 'spotlight-own';
        if (p.kind !== 'post' || p.parent || p.reposted_by) throw 'spotlight-kind';
        if (![1, 2, 3].includes(r.hours)) throw 'spotlight-hours';
        if (lit().some(s => s.account === me.id)) throw 'spotlight-have';
        if (lit().length >= 3) throw 'spotlight-full';
        if (mode !== 'verified') throw 'cant-shop';
        if (ready < 100 * r.hours) throw 'short';
        ready -= 100 * r.hours;
        const at = clock();
        spotlit.push({ post: p.id, account: me.id, starts: at, ends: at + r.hours * 3600 });
        spotlights.unshift({ id: spotlights.length + 1, post: p.id, hours: r.hours, rays: 100 * r.hours, at });
        return spotlightStatus();
      }
      case 'wear':
        if (r.item && !owned.has(r.item)) throw 'refused';
        if (r.slot === 'send' || r.slot === 'stickers') throw 'invalid';
        put(r.slot, r.item);
        return shop();
      case 'rays': return {
        active:mode==='verified',eligible:mode==='verified',balance:ready,pending:0,today:earned,daily_cap:30,
        settles:null,hold_days:0,spendable:ready,shop:bought,supers,super_price:5,free:false,spotlights,
        pets:[{id:2,kind:'food',meals:7,rays:7,at:now-2000},{id:1,kind:'adopt',meals:3,rays:10,at:now-80000}],
        // Shouts made here in Messages, and one from yesterday.
        shouts:[...sampleShouts,{id:1,at:now-26*3600,rays:50,message:'Who’s mining tonight? Come say hi 👋',ended:true}],
        streak:[true,true,true,true,false,false,false],
        payouts:cashed,
        events:[
          {kind:'wheel',id:9,rays:50,target:3,at:now-60,status:'settled'},
          {kind:'got_reply',from:people[0],id:8,rays:2,target:98,at:now-120,status:'settled'},
          {kind:'chat_reaction',from:people[1],id:7,rays:0.25,target:13,at:now-1500,status:'settled'},
          {kind:'got_reaction',from:people[2],id:6,rays:0.5,target:98,at:now-2700,status:'settled'},
          {kind:'post',id:5,rays:1,target:98,at:now-3900,status:'settled'},
          {kind:'chat_reaction',from:people[3],id:4,rays:0.25,target:15,at:now-6600,status:'settled'},
          {kind:'got_repost',from:people[4],id:3,rays:3,target:98,at:now-86400,status:'settled'},
          {kind:'reply',id:2,rays:0.5,target:100,at:now-90000,status:'settled'},
          {kind:'streak',id:1,rays:5,target:0,at:now-95000,status:'settled'},
        ],
      };
      case 'preference': return {on:translation};
      case 'translate': return {translations:Object.fromEntries(r.ids.map(id => [id,id === 94 && r.lang === 'en' ? 'Good morning to all the miners. #mining' : null]))};
      case 'set_translation': translation = r.on; return {};
      case 'follow':
        if (r.on) following.add(r.id); else following.delete(r.id);
        return social(r.id);
      case 'upload': {
        const name = 'preview-' + ++next;
        pictures.set(name,r.data);
        return {name};
      }
      case 'gifs': return {gifs:[squareGif, tallGif, wideGif],next:null};
      case 'publish': {
        const {body, parent, reply_to, quote, pictures, poll, gif} = r.post;
        const post = make(++next,1,body,{created:Math.floor(Date.now()/1000),parent,reply_to,
          quote:quote ? find(quote) : undefined, gif, pictures:pictures?.map(name => ({name})),
          mentions:all.filter(p => body.includes('@'+p.name)).map(p => p.name),
          poll:poll && {voted:null,closed:false,ends:now+poll.hours*3600,total:0,options:poll.options.map(text => ({text,votes:0}))},
        });
        if (parent) {
          const root = find(parent);
          root.replies = (root.replies ?? 0)+1;
          replies.push(post);
        } else posts.unshift(post);
        earned += parent ? 0.5 : 1;
        ready += parent ? 0.5 : 1;
        return {id:post.id};
      }
      case 'delete': {
        const p = find(r.id);
        if (!p.mine) throw 'refused';
        if (p.parent) {
          const root = find(p.parent);
          root.replies = (root.replies ?? 1)-1;
          replies.splice(replies.indexOf(p),1);
        } else posts.splice(posts.indexOf(p),1);
        return {removed:true};
      }
      case 'vote': {
        const poll = find(r.id).poll!;
        if (poll.voted != null) throw 'refused';
        poll.voted = r.option; poll.total++;
        const item = poll.options[r.option]!;
        item.votes = (item.votes ?? 0)+1;
        return poll;
      }
      case 'react': {
        const p = find(r.id);
        const reactions = p.reactions ??= [];
        let item = reactions.find(a => a.emoji === r.emoji);
        // As supers.rs does: 5 Rays, once per emoji, and it stays.
        if (r.super) {
          if (item?.super_me) throw 'super-again';
          if (ready < 5) throw 'short';
          ready -= 5;
          if (!item) { item = {emoji:r.emoji,count:0,me:false,names:[]}; reactions.push(item); }
          if (!item.me) { item.me = true; item.count++; item.names = [...item.names ?? [], me.name]; }
          Object.assign(item, { super: (item.super ?? 0) + 1, super_at: Math.floor(Date.now() / 1000), super_me: true });
          supers.unshift({ id: supers.length + 1, emoji: r.emoji, place: 'post', target: p.id, rays: 5, at: Math.floor(Date.now() / 1000) });
          return {on:true,super:true,balance:ready};
        }
        if (item?.super_me) throw 'super-stays';
        if (!item) { item = {emoji:r.emoji,count:0,me:false,names:[]}; reactions.push(item); }
        item.me = !item.me;
        item.count += item.me ? 1 : -1;
        item.names = item.me ? [...item.names ?? [], me.name] : item.names?.filter(n => n !== me.name);
        p.reactions = reactions.filter(a => a.count);
        return {on:item.me};
      }
      case 'repost': {
        const p = find(r.id);
        p.reposted = !p.reposted;
        p.reposts = (p.reposts ?? 0) + (p.reposted ? 1 : -1);
        p.reposted_by = p.reposted ? me : undefined;
        return {reposted:p.reposted};
      }
      case 'share': return {id:share(find(r.id),r.body)};
      case 'tip': {
        const p = find(r.id);
        return p.tips = {count:(p.tips?.count ?? 0)+1,orn:Number(p.tips?.orn ?? 0) + payments[r.seq-1]!};
      }
      case 'report': case 'open': return {};
    }
  }

  return {
    offline:true,
    async picture(name) { const src = pictures.get(name); if (!src) throw 'not-found'; return src; },
    async simulateTip(amount) { return {from:'sample-only',seq:payments.push(Math.round(Number(amount)*1e9))}; },
    async request<R extends CommunityRequest>(viewer: number | null, request: R): Promise<Results[R['kind']]> {
      if (viewer && viewer !== me.id) throw 'account-changed';
      return JSON.parse(JSON.stringify(result(request)));
    },
  };
}
