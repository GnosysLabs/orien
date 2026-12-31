<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import type { CommunityClient, Person } from '../../services/community.ts';
  import { useRobot } from '../../services/robots.ts';
  import Picture from '../messages/Picture.svelte';
  import Mark from '../../components/Mark.svelte';
  import PersonalSeal from './PersonalSeal.svelte';
  import type { Design } from './personal.ts';

  const { t, format, settings } = display();

  let { person, name, portrait, load, design }: {
    person?: Person; name: string; portrait?: string; load?: CommunityClient['picture']; design?: Design;
  } = $props();
  const robot = useRobot();
  const holder = $derived(person?.name ?? name);
  const joined = $derived(person?.created ? new Date(person.created * 1000) : undefined);
  const date = $derived(joined?.toLocaleDateString(settings.language === 'en' ? 'en-GB' : settings.language, {
    day: '2-digit', month: 'short', year: 'numeric', timeZone: 'UTC'
  }).toLocaleUpperCase(settings.language));
  // Decorative lines use only public membership fields. Keep the original spelling above.
  const serial = $derived(person?.id ? 'ON' + String(person.id).padStart(7, '0') : '');
  const letters = $derived(holder.normalize('NFKD').replace(/\p{Mark}/gu, '').toUpperCase().replace(/[^A-Z0-9]+/g, '<'));
  const memberLine = $derived(('ID<ORN<' + letters).padEnd(30, '<').slice(0, 30));
  const issueLine = $derived((serial + '<<ORN<' + (joined?.toISOString().slice(0,10).replaceAll('-', '') ?? '') + '<VOL01').padEnd(30, '<').slice(0, 30));
</script>

{#snippet fallback()}
  <img src={robot(holder)} alt={format('{0}’s avatar', holder)}/>
{/snippet}

<div class="document">
  <div class="mast">
    <span>{t('Passport')}</span>
    <Mark size={24}/>
    <strong>Orien Network</strong>
  </div>
  <div class="codes">
    <div>{t('Type')}<b>ID</b></div>
    <div>{t('Code')}<b>ORN</b></div>
    <div>{t('Passport no.')}<b>{serial || '—'}</b></div>
  </div>
  <div class="record">
    <div class="portrait">
      {#if portrait}
        <img src={portrait} alt={format('{0}’s profile picture', holder)}/>
      {:else if person?.picture && load}
        {#key person.picture}
          <Picture file={person.picture} {load} label={format('{0}’s profile picture', holder)} {fallback}/>
        {/key}
      {:else if person}
        {@render fallback()}
      {/if}
    </div>
    <div class="fields">
      <div>{t('Member name')}<b dir="auto" class:long={holder.length > 13} class:extra={holder.length > 26}>{holder}</b></div>
      <div>{t('Member since')}<b>{date ?? '—'}</b></div>
      <div>{t('Volume')}<b>I</b></div>
    </div>
    {#if !design}
      <svg class="rosette" viewBox="0 0 100 100" stroke="currentColor" fill="none" aria-hidden="true">
        <circle cx="50" cy="50" r="47" stroke-width="1.6"/>
        <circle cx="50" cy="50" r="43" stroke-dasharray="1 3"/>
        {#each Array(24) as _, i}
          <ellipse cx="50" cy="50" rx="39" ry="18" transform="rotate({i*7.5} 50 50)" stroke-width=".8"/>
        {/each}
        <path d="M50 33L54 46 67 50 54 54 50 67 46 54 33 50 46 46Z" fill="currentColor"/>
      </svg>
    {/if}
  </div>
  <div class="autograph" aria-hidden="true">
    <span class:long={holder.length > 17} dir="auto">{holder}</span>
    {#if !design}
      <svg viewBox="0 0 108 44" stroke="currentColor" fill="none">
        {#each Array(12) as _, i}
          <path d="M1 {i*2+12} Q25 {i*3-14} 54 {i*1.6+13} T107 {i*1.5+13}"/>
        {/each}
      </svg>
    {/if}
  </div>
  {#if design}
    <div class="personal"><PersonalSeal {design} name={holder}/></div>
  {/if}
  <div class="strip" aria-hidden="true">{memberLine}<br/>{issueLine}</div>
</div>

<style>
  .document { position:absolute; inset:0; container-type:inline-size; color:#1d3848;
    background:linear-gradient(140deg,#62a5b624,transparent 35%,#b0755612 63%,#74aeac2b); }
  .mast,.codes,.record,.autograph { position:absolute; left:7%; right:7%; }
  .mast { top:2.5%; height:12%; display:flex; align-items:center; justify-content:space-between;
    border-bottom:3px double #3c656f99; }
  .mast span { font:600 4cqw Georgia,serif; letter-spacing:.1em; text-transform:uppercase; }
  .mast strong { font:normal 5.8cqw Georgia,serif; letter-spacing:.01em; }
  .codes,.fields { font:600 max(9px,2.8cqw)/1.2 system-ui,sans-serif; text-transform:uppercase;
    letter-spacing:.09em; color:#456570; }
  .codes { top:18%; display:grid; grid-template-columns:23% 26% 51%; }
  .codes b,.fields b { display:block; margin-top:1cqw; font:600 4.1cqw/1.16 ui-monospace,monospace;
    letter-spacing:.035em; color:#182e39; }
  .codes div:last-child b { color:#88432e; letter-spacing:.09em; }
  .record { top:31%; height:36%; display:grid; grid-template-columns:40% minmax(0,1fr); grid-template-rows:minmax(0,1fr); gap:9%; }
  .portrait { min-height:0; overflow:hidden; position:relative; background:#adc5c3; border:1px solid #57727888;
    box-shadow:0 0 0 2px #fff6; }
  .portrait img { width:100%; height:100%; object-fit:cover; display:block; }
  .portrait :global(img) { object-position:center 38%; filter:saturate(.8) contrast(.98); }
  @media (prefers-reduced-motion:no-preference) {
    /* A new photo may still be downloading if the account menu has the old one. */
    .portrait :global(span img) { animation:develop .18s ease-out; }
  }
  @keyframes develop { from { opacity:0; } }
  .portrait::after { content:''; position:absolute; inset:0; background:repeating-linear-gradient(0deg,#ffe9bc16 0 1px,transparent 1px 3px); }
  .fields { display:flex; flex-direction:column; justify-content:space-between; min-width:0; }
  .fields b[dir] { text-transform:none; overflow-wrap:anywhere; font:600 4.8cqw/1.1 system-ui,sans-serif; letter-spacing:0; }
  .fields b.long { font-size:4cqw; }
  .fields b.extra { font-size:3.3cqw; }
  .rosette { position:absolute; width:23%; left:23%; bottom:-9%; color:#a04b34; opacity:.73; mix-blend-mode:multiply; transform:rotate(-14deg); }
  .personal { position:absolute; width:25%; right:6%; bottom:20.5%; mix-blend-mode:multiply; transform:rotate(-9deg); }
  @container (max-width:280px) {
    .record { column-gap:5%; }
    .fields > div:last-child { font-size:min(1em,3.45cqw); }
  }
  .autograph { top:70%; height:11%; display:flex; align-items:center; justify-content:space-between; }
  .autograph span { font:500 7cqw/1.2 'Orien Caveat',cursive; color:#293a62; transform:rotate(-4deg);
    overflow:hidden; white-space:nowrap; max-width:64%; padding-inline:2%; }
  .autograph .long { font-size:4.6cqw; }
  .autograph svg { width:32%; color:#387675; opacity:.52; }
  .strip { position:absolute; inset:83% 0 0; display:grid; place-content:center; background:#41858910;
    border-top:1px solid #46818a55; font:600 4.25cqw/1.44 ui-monospace,monospace; letter-spacing:.075em; }
</style>
