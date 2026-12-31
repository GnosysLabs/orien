<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { untrack } from 'svelte';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import Check from '@lucide/svelte/icons/check';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import Mark from '../../components/Mark.svelte';
  import PersonalSeal from './PersonalSeal.svelte';
  import PersonalArt from './PersonalArt.svelte';
  import { shapes, pictures, colours, inks, countryList, initial, type Design } from './personal.ts';

  const { t, tr, settings } = display();

  let { name, saved, back, apply, writing, failure }: {
    name: string; saved?: Design; back(): void; apply(design: Design): Promise<void>; writing: boolean; failure: string;
  } = $props();
  let draft = $state(untrack(() => ({ ...(saved ?? initial) })));
  const countries = $derived(countryList(settings.language));
  const id = $props.id();
  function pick<T>(values: readonly T[], current: T) {
    const choices = values.filter(value => value !== current);
    return choices[Math.floor(Math.random() * choices.length)]!;
  }
  function shuffle() {
    draft.shape = pick(shapes, draft.shape);
    draft.ink = pick(colours, draft.ink);
    draft.picture = pick(pictures, draft.picture);
  }
  function save() {
    if (!writing) void apply({ ...draft, motto: draft.motto.trim() });
  }
</script>

<div lang={settings.language} class="studio">
  <header>
    <button class="icon" disabled={writing} aria-label={t('Back to passport')} onclick={back}><ChevronLeft size={19}/></button>
    <h2>{t('Personal stamp')}</h2>
    <button class="action shuffle" disabled={writing} onclick={shuffle}><Shuffle size={15}/>{t('Shuffle')}</button>
  </header>
  <div class="desk" inert={writing}>
    <div class="mat">
      <div class="paper">
        <svg class="lines" viewBox="0 0 360 450" preserveAspectRatio="none" fill="none" aria-hidden="true">
          {#each Array(68) as _, i}
            <path d="M-10 {i*7-7}q90 {34*Math.sin(i*.13)} 190 0t190 0" stroke="#3d888c" stroke-width=".6" opacity=".17"/>
          {/each}
          {#each Array(32) as _, i}
            <ellipse cx="25" cy="451" rx="153" ry="70" transform="rotate({i*5.625} 25 451)" stroke="#af8133" stroke-width=".6" opacity=".23"/>
            <ellipse cx="345" cy="0" rx="136" ry="63" transform="rotate({i*5.625} 345 0)" stroke="#af8133" stroke-width=".6" opacity=".19"/>
          {/each}
        </svg>
        <div class="mast"><Mark size={21}/>{t('Passport')}<span></span>{t('Proof')}</div>
        <div class="impression">
          <PersonalSeal {name} design={draft} proof/>
        </div>
        <div class="signature"><span dir="auto">{name}</span></div>
      </div>
    </div>

    <div class="controls">
      <div role="group" aria-label={t('Illustration')}>
        <div class="caption">{t('Illustration')}<span>{tr(draft.picture)}</span></div>
        <div class="pictures">
          {#each pictures as picture}
            <button aria-label={tr(picture)} title={tr(picture)} aria-pressed={draft.picture === picture}
              onclick={() => draft.picture = picture} style:color={inks[draft.ink]}>
              <svg viewBox="-83 -83 166 166" aria-hidden="true"><PersonalArt {picture}/></svg>
            </button>
          {/each}
        </div>
      </div>
      <div role="group" aria-label={t('Stamp shape')}>
        <div class="caption">{t('Shape')}<span>{tr(draft.shape)}</span></div>
        <div class="shapes">
          {#each shapes as shape}
            <button aria-label={tr(shape)} title={tr(shape)} aria-pressed={draft.shape === shape} onclick={() => draft.shape = shape}>
              <svg width="33" height="30" viewBox="-20 -18 40 36" fill="none" stroke="currentColor" aria-hidden="true">
                {#if shape === 'Round'}<circle r="14"/><circle r="10.5"/>
                {:else if shape === 'Arch'}<path d="M-12 14V-2A12 12 0 0 1 12-2V14ZM-9 10V-2A9 9 0 0 1 9-2V10ZM-9 6H9"/>
                {:else if shape === 'Octagon'}<path d="M-6-14H6L14-6V6L6 14H-6L-14 6V-6ZM-4-10H4L10-4V4L4 10H-4L-10 4V-4Z"/>
                {:else if shape === 'Parallelogram'}<path d="M-10-12H17L10 12H-17ZM-7-8H12L7 8H-12Z"/>
                {:else if shape === 'Hexagon'}<path d="M-10-13H10L16 0L10 13H-10L-16 0ZM-8-10H8L12 0L8 10H-8L-12 0Z"/>
                {:else if shape === 'Postage'}
                  <path d="M-14-14{'q3.5 4 7 0'.repeat(4)}{'q-4 3.5 0 7'.repeat(4)}{'q-3.5-4-7 0'.repeat(4)}{'q4-3.5 0-7'.repeat(4)}Z"/>
                  <rect x="-9" y="-9" width="18" height="18"/>
                {:else}<rect x="-16" y="-12" width="32" height="24" rx="3"/><rect x="-12" y="-8" width="24" height="16"/>
                {/if}
              </svg>
            </button>
          {/each}
        </div>
      </div>
      <div role="group" aria-label={t('Ink colour')}>
        <div class="caption">{t('Ink')}<span>{tr(draft.ink)}</span></div>
        <div class="inks">
          {#each colours as ink}
            <button aria-label={tr(ink)} title={tr(ink)} aria-pressed={draft.ink === ink}
              style:background-color={inks[ink]} onclick={() => draft.ink = ink}>
              {#if draft.ink === ink}<Check size={17}/>{/if}
            </button>
          {/each}
        </div>
      </div>
      <div>
        <label for="{id}-motto" class="caption">{t('Motto')}<span>{draft.motto.length} / 24</span></label>
        <input id="{id}-motto" maxlength="24" placeholder="Orien Network" autocomplete="off" bind:value={draft.motto}/>
      </div>
      <div>
        <label for="{id}-region" class="caption">{t('Country or region')}<span>{t('Optional')}</span></label>
        <select id="{id}-region" bind:value={draft.country}>
          <option value="">{t('No country')}</option>
          {#each countries as country}<option value={country.code}>{country.name}</option>{/each}
        </select>
      </div>
    </div>
  </div>
  <footer>
    {#if failure}<span role="alert">{failure}</span>
    {:else}<span>{t('Your stamp syncs privately across your devices. Only people you swap with can see it.')}</span>{/if}
    <button class="action" disabled={writing} onclick={back}>{t('Cancel')}</button>
    <button class="action save" disabled={writing} onclick={save}><Check size={16}/>{writing ? t('Saving…') : t('Save stamp')}</button>
  </footer>
</div>

<style>
  .studio { width:min(820px,100vw - 38px); padding:20px 24px; overflow-y:auto; overscroll-behavior:contain; }
  header, footer, .caption, .inks, .mast { display:flex; align-items:center; gap:10px; }
  header { margin-bottom:18px; }
  h2 { font:normal 26px Georgia,serif; letter-spacing:-.5px; }
  header .icon { margin-left:-8px; }
  .shuffle { margin-left:auto; }
  .desk { display:grid; grid-template-columns:1fr 1fr; gap:26px; }
  .mat { display:flex; position:relative; border-radius:14px; padding:13px;
    background:repeating-linear-gradient(35deg,#ffffff05 0 1px,#0001 1px 3px),linear-gradient(120deg,#244359,#122738);
    box-shadow:inset 0 1px 2px #fff4,0 4px 12px #0003; }
  .mat::before { content:''; position:absolute; inset:6px; border:1px dashed #c0ac77aa; border-radius:10px; }
  .paper { width:100%; position:relative; overflow:hidden; border-radius:5px; isolation:isolate; color:#37525b;
    background:linear-gradient(125deg,#dce3d844,transparent 45%,#dead501f),#fbf5e1; box-shadow:0 2px #bda988,0 3px #fef8eb,0 5px 5px #0006; }
  .lines { position:absolute; width:100%; height:100%; z-index:-1; }
  .mast { position:absolute; inset:3% 6% auto; font:600 11px ui-monospace,monospace; letter-spacing:.17em; text-transform:uppercase; }
  .mast span { flex:1; height:3px; border-block:1px solid #43637077; }
  .impression { position:absolute; width:83%; top:49%; left:50%; transform:translate(-50%,-50%) rotate(-9deg); mix-blend-mode:multiply; }
  .signature { position:absolute; inset:auto 15% 5%; border-bottom:1px solid #576f7777; text-align:center; }
  .signature span { display:block; font:500 28px 'Orien Caveat',cursive; color:#283d62; transform:rotate(-4deg); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .controls { display:grid; gap:17px; min-width:0; }
  .caption { justify-content:space-between; margin-bottom:8px; font:550 13px system-ui; }
  .caption span, footer span { color:var(--dim); font:400 12px/1.4 system-ui; }
  .pictures,.shapes { display:grid; gap:8px; grid-template-columns:repeat(7,1fr); }
  .pictures button, .shapes button { display:grid; place-items:center; border-radius:8px; padding:0; border:1px solid var(--stroke); }
  .pictures button { background:#f7f0d9; aspect-ratio:1; width:100%; }
  .pictures svg { width:96%; }
  .shapes svg { max-width:90%; }
  .shapes button { height:46px; background:var(--surface); color:var(--dim); }
  .shapes button[aria-pressed=true] { background:#f7f0d9; color:#253e47; }
  .inks { justify-content:space-between; padding:3px; gap:5px; }
  .inks button { width:9%; max-width:34px; aspect-ratio:1; border:1px solid #ffffff3d; display:grid; place-items:center; padding:0;
    border-radius:50%; box-shadow:inset 0 2px 4px #0003; color:white; }
  button[aria-pressed=true] { outline:2px solid var(--ink); outline-offset:2px; }
  .studio button:focus-visible, .studio select:focus-visible { outline:2px solid var(--accent); outline-offset:2px; }
  .studio input:focus { outline:none; border-color:var(--accent); box-shadow:inset 0 0 0 1px var(--accent); }
  button[aria-pressed=false]:hover { outline:1px solid var(--dim); outline-offset:1px; }
  input, select { display:block; width:100%; min-width:0; background:var(--surface); border:1px solid var(--stroke);
    border-radius:8px; height:38px; padding:0 10px; color:var(--ink); font:14px system-ui; }
  footer { margin-top:20px; padding-top:16px; border-top:1px solid var(--stroke); }
  footer span { flex:1; min-width:0; }
  footer button { flex:none; white-space:nowrap; min-height:36px; }
  .save { color:#142f38; background:#f7f0d9; padding:0 18px; font-weight:600; }
  .save:enabled:hover { color:#142f38; background:#fff9e9; }
  @media (min-width:691px) and (max-height:670px) {
    .studio { width:min(770px,100vw - 38px); padding:12px 18px; }
    header { margin-bottom:10px; }
    .desk { gap:20px; }
    .controls { gap:8px; }
    .caption { margin-bottom:5px; }
    .shapes button { height:38px; }
    footer { margin-top:10px; padding-top:10px; }
  }
  @media (max-width:690px) {
    .studio { width:min(100vw - 36px,420px); padding:14px; }
    header { margin-bottom:12px; }
    h2 { font-size:21px; }
    .desk { grid-template-columns:1fr; gap:10px; }
    .mat { height:clamp(116px,100dvh - 650px,220px); padding:10px; }
    .impression { width:auto; height:94%; aspect-ratio:1; top:50%; }
    .signature, .mast { display:none; }
    .controls { gap:8px; }
    .caption { margin-bottom:5px; }
    .pictures, .shapes { gap:6px; }
    .shapes button { height:40px; }
    footer { justify-content:end; flex-wrap:wrap; padding-top:8px; margin-top:10px; }
    footer span { flex-basis:100%; }
  }
  @media (max-width:560px) { .studio { width:100vw; max-width:100%; } }

  :global(.phone) .studio :is(button,input,select) { min-width:44px; min-height:44px; }
  :global(.phone) .studio :is(input,select) { height:44px; }
  :global(.phone) .controls { container-type:inline-size; }
  :global(.phone) .pictures, :global(.phone) .shapes { gap:4px; }
  :global(.phone) .pictures svg { max-width:42px; }
  :global(.phone) .inks { display:grid; grid-template-columns:repeat(8,1fr); gap:0; padding:0; justify-items:center; }
  :global(.phone) .inks button { width:44px; max-width:none; padding:5px; background-clip:content-box; border:0; box-shadow:none; outline-offset:-3px; }
  :global(.phone) .studio button[aria-pressed=true] { outline-offset:-1px; }
  :global(.phone) .studio .inks button[aria-pressed=true] { outline-offset:-3px; }
  @container (width < 352px) {
    :global(.phone) .inks { grid-template-columns:repeat(4,1fr); }
  }
  @container (width < 332px) {
    :global(.phone) .pictures { grid-template-columns:repeat(5,1fr); }
    :global(.phone) .shapes { grid-template-columns:repeat(4,1fr); }
  }
</style>
