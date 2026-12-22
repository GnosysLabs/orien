<script lang="ts">
  import X from '@lucide/svelte/icons/x';
  import Locate from '@lucide/svelte/icons/locate-fixed';
  import Check from '@lucide/svelte/icons/check';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import Orien from '../pets/Orien.svelte';
  import { sites, type Project, type Chronicle, type Resident } from './world.ts';
  import { landmark } from './landmarks.ts';
  import { paint } from './paint.ts';
  import { activities } from './scene.ts';

  let { village, helpDue, residents, district, close, follow, locate, contribute, busy }: {
    village: Chronicle; helpDue: number; residents: Resident[]; district: number; close: () => void;
    follow: (plot: number) => void; locate: (site: Project) => void;
    contribute: (site: Project) => Promise<void>; busy: boolean;
  } = $props();
  const preferences = display();
  const { t, tr } = preferences;
  const titles = {fountain:'Fountain',playground:'Playground',observatory:'Observatory',lighthouse:'Lighthouse',carnival:'Carnival'} as const;
  const topics: Record<string,string> = { ...activities, arrival:'New neighbor', catch:'Big catch', best:'Best friends' };
  const stories: Record<string,string> = {
    arrival: 'moved in! There’s a new cottage in the village.',
    catch: 'reeled in a fish nearly as big as an Orien.',
    best: 'made time for another outing together.',
    festival: 'brought a paper lantern home from the festival.',
    derby: 'earned a souvenir cup at the fishing tournament.',
    gift: 'traded little presents.',
    chase: 'called a truce after a spirited game of chase.',
    meteors: 'stayed up to watch the stars streak across the sky.',
    bonfire: 'warmed up beside the bonfire on the green.',
    merchant: 'stopped by the traveling merchant’s cart.',
    visitor: 'met a woodland spirit by the river.',
    birthday: 'celebrated another year with cake and balloons.',
  };
  const date = $derived(new Intl.DateTimeFormat(preferences.settings.language,{hour:'numeric',minute:'2-digit'}));
  const board = $derived(village.projects);
  let now = $state(performance.now());
  $effect(() => {
    if (!helpDue) return;
    now = performance.now();
    const timer = setInterval(() => now = performance.now(), 1000);
    return () => clearInterval(timer);
  });
  const seconds = $derived(Math.max(0, Math.ceil((helpDue - now) / 1000)));
  const clock = $derived([Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
    .map(part => String(part).padStart(2, '0')).join(':'));
  const people = $derived(new Map(residents.map(r=>[r.plot,r])));
  let projects = $state(false);
  let sending = $state<Project>();
  let failed = $state(false);
  async function help(kind: Project) {
    if (busy || sending) return;
    sending = kind;
    failed = false;
    try { await contribute(kind); } catch { failed=true; } finally { sending=undefined; }
  }
  function thumbnail(node: HTMLCanvasElement, kind: Project) {
    const g=node.getContext('2d')!;
    const {x,y}=sites[kind];
    g.translate(74-x*2,138-y*2);
    landmark(paint(g,2),{kind,goal:1,progress:1,finished:0},1);
  }
</script>

<Modal title={t('Orienverse')+' '+t('Gazette')} size="wide" bare {close} busy={!!sending}>
  <div class="paper">
    <div class="mast">
      <small>{district===0 ? 'Ornlandia' : t('Neighborhood')+' '+(district+1)}</small>
      <h2>{t('Orienverse')} <em>{t('Gazette')}</em></h2>
      <button aria-label={t('Close')} onclick={close} disabled={!!sending}><X size={19}/></button>
    </div>
    <nav>
      <button aria-pressed={!projects} onclick={()=>projects=false}>{t('Gazette')}</button>
      <button aria-pressed={projects} onclick={()=>projects=true}>{t('Village projects')}</button>
    </nav>
    <div class="spread" class:building={projects}>
      <section class="archive">
        {#each village.news as article}
          {@const pet=people.get(article.plot)}
          {@const peer=article.peer ? people.get(article.peer) : undefined}
          {@const pair=peer && ['best','chase','gift'].includes(article.kind)}
          {#if pet && topics[article.kind]}
            <button class="story" onclick={()=>follow(article.plot)} disabled={!!sending}>
              <span class="photo">
                <Orien seed={pet.seed} stage={pet.stage} evo={pet.evo} outfit={pet.outfit} size={52} portrait/>
                {#if peer && pair}<span><Orien seed={peer.seed} stage={peer.stage} evo={peer.evo} outfit={peer.outfit} size={37} portrait/></span>{/if}
              </span>
              <span class="copy">
                <small>{date.format((article.turn+(article.kind==='arrival'?0:1))*90000)} · {tr(topics[article.kind]!)}</small>
                <span><b>{pet.name||'Orien'}{peer && pair ? ' & ' + (peer.name||'Orien') : ''}</b>
                  {#if preferences.settings.language==='en'} {stories[article.kind]}{/if}
                </span>
              </span>
            </button>
          {/if}
        {:else}<p>{t('No news yet')}</p>{/each}
      </section>
      <section class="projects">
        <h3>{t('Village projects')}</h3>
        {#if board.helped && helpDue}
          <p class="cooldown"><Check size={15}/>{t('Help again in')} <span role="timer">{clock}</span></p>
        {:else}
          <p role="status">{board.helped ? t('You helped today') : t('One free contribution every 24 hours')}</p>
        {/if}
        {#if failed}<p role="alert">{t('Couldn’t reach Orien Network. Try again.')}</p>{/if}
        {#each board.items as item (item.kind)}
          {@const kind=item.kind}
          {#if sites[kind]}
            <div class="row">
              <button class="site" title={t(titles[kind])} onclick={()=>locate(kind)} disabled={!!sending}>
                <canvas width="148" height="164" use:thumbnail={kind}></canvas>
                <span>
                  <strong>{t(titles[kind])} <Locate size={13}/></strong>
                  <span class="meter"><i style:width={100*item.progress/item.goal+'%'}></i></span>
                </span>
              </button>
              <span class="count">{item.progress}/{item.goal}</span>
              {#if item.finished!=null}
                <span class="done"><Check size={17}/></span>
              {:else if !board.helped}
                <button class="help" disabled={busy || !!sending} onclick={()=>help(kind)}>{sending===kind?'…':t('Lend a hand')}</button>
              {/if}
            </div>
          {/if}
        {/each}
      </section>
    </div>
  </div>
</Modal>

<style>
  .paper {background:linear-gradient(96deg,#fff6df,#f9edcf 48%,#f1dfbe 50%,#fcf0d4 53%,#fff4da);color:#352732;padding:20px 26px 24px;display:flex;flex-direction:column;min-height:0;}
  button {color:inherit;cursor:pointer;text-align:start;}
  button:focus-visible {outline:2px solid #805237;outline-offset:-2px;}
  button:enabled:hover {background:#99531315;}
  .mast {display:grid;grid-template-columns:1fr auto 1fr;align-items:center;border-top:2px solid;border-bottom:4px double;padding:11px 0;margin-bottom:12px;}
  .mast button {justify-self:end;border:1px solid #6f503c55;padding:7px;border-radius:50%;display:flex;}
  h2,h3,.copy {font-family:Georgia,serif;}
  h2 {font-size:clamp(26px,4vw,44px);letter-spacing:-.045em;line-height:1.1;text-align:center;}
  em {color:#933d32;}
  h3 {font-size:25px;letter-spacing:-.035em;}
  small {font:700 10px/1.3 system-ui;text-transform:uppercase;color:#903b2f;letter-spacing:.09em;}
  .spread {display:grid;grid-template-columns:1fr 1fr;min-height:0;height:min(416px,calc(100dvh - 175px));}
  section {overflow:auto;min-width:0;}
  .archive {padding-inline-end:19px;}
  .projects {border-inline-start:1px solid #a6865e75;padding:4px 0 0 24px;}
  .projects p {font-size:13px;margin:3px 0 10px;color:#715744;}
  .projects .cooldown {display:flex;align-items:center;gap:6px;color:#275841;font-weight:600;}
  .cooldown span {font-variant-numeric:tabular-nums;letter-spacing:.03em;}
  .row,.site,.story,.done {display:flex;align-items:center;gap:10px;}
  .story {gap:18px;width:100%;padding:14px 8px;border-bottom:1px solid #90684055;font-size:16px;line-height:1.25;}
  .story:first-child {font-size:20px;}
  .photo {position:relative;flex-shrink:0;background:#f2d8a7;border:3px solid #fffdf1;transform:rotate(-4deg);box-shadow:0 1px 4px #63392055;}
  .photo span {position:absolute;bottom:-4px;right:-13px;}
  .story:nth-child(even) .photo {background:#bcdccc;transform:rotate(4deg);}
  .copy {overflow-wrap:anywhere;}
  .copy small {display:block;margin-bottom:4px;}
  .row {border-top:1px solid #90684055;gap:8px;}
  .site {flex:1;min-width:0;padding:3px;}
  .site>span {flex:1;min-width:0;}
  .site strong {font-size:14px;display:flex;align-items:center;gap:6px;overflow-wrap:anywhere;}
  canvas {width:52px;height:58px;image-rendering:pixelated;}
  .count {color:#765640;font-size:12px;font-variant-numeric:tabular-nums;}
  .meter {display:block;overflow:hidden;height:6px;background:#dac5a4;border-radius:4px;margin-top:6px;}
  i {display:block;height:100%;background:#427652;}
  .done {color:#2e683e;}
  .help {color:#fff8eb;background:#275841;font-size:12px;font-weight:650;border-radius:9px;padding:9px 12px;}
  .help:enabled:hover {background:#397558;}
  .help:disabled {opacity:.6;}
  @media(max-width:850px){.paper {padding:12px;}.projects {padding-inline-start:14px;}.site {gap:4px;}canvas {width:35px;height:40px;}.help{padding:8px;}.story{font-size:14px;}.mast small {letter-spacing:0;}}
  nav { display:none; }
  @media (max-width:700px) {
    .paper { padding:14px 12px max(var(--safe-bottom,env(safe-area-inset-bottom)),12px); }
    .mast { grid-template-columns:1fr auto; gap:5px; padding:5px 0; margin-bottom:8px; }
    .mast small { display:none; }
    h2 { font-size:clamp(21px,6.8vw,32px); text-align:start; }
    .mast button { width:44px; height:44px; display:grid; place-items:center; border:0; }
    nav { display:flex; flex:none; padding:3px; border-radius:13px; margin-bottom:6px; background:#62381916; }
    nav button { flex:1; font-weight:650; font-size:13px; min-height:42px; padding:4px; text-align:center; border-radius:10px; }
    nav button[aria-pressed=true] { background:#fffaf0; box-shadow:0 1px 4px #62381930; color:#88392d; }
    .spread { display:flex; flex-direction:column; height:min(62dvh,540px); min-height:0; }
    .archive, .projects { padding:0; border:0; overscroll-behavior:contain; }
    .building .archive, .spread:not(.building) .projects, h3 { display:none; }
    .story { padding:14px 6px; font-size:16px; }
    .story:first-child { font-size:18px; }
    .site { min-height:62px; }
    .site strong { font-size:13px; }
    .help { text-align:center; min-height:44px; max-width:34%; }
  }
  @media (max-height:500px) and (orientation:landscape) {
    .mast { padding:0; margin-bottom:4px; }
    .spread { height:calc(100dvh - 130px); }
    .help { min-height:40px; }
  }
</style>
