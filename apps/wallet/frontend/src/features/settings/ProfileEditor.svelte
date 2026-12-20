<script module lang="ts">
  // A refresh or quick return to Settings must read after the previous editor's last write.
  const writes = new WeakMap<SettingsService, Promise<void>>();
</script>

<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { autoGrow } from '../../components/autoGrow.ts';
  import Dropdown from '../../components/Dropdown.svelte';
  import SignIn from './SignIn.svelte';
  import Featured from './Featured.svelte';
  import type { CommunityClient } from '../../services/community.ts';
  import { onMount, onDestroy } from 'svelte';
  import Camera from '@lucide/svelte/icons/camera';
  import Avatar from '../messages/Avatar.svelte';
  import { setupRobots } from '../../services/robots.ts';
  import { pictureProblem, pictureTypes, readPicture } from '../../services/profilePicture.ts';
  import { settingsProblem, type Me, type ProfileFields, type SettingsService } from '../../services/settings.ts';

  const { t } = display();
  let { service, picture, onSaved, community }: {
    service: SettingsService; picture?: (name: string) => Promise<string>; onSaved?: () => void; community?: CommunityClient;
  } = $props();
  onDestroy(setupRobots());
  let signedOut = $state(false);

  let me = $state<Me | null>(null);
  let loading = $state(true);
  let problem = $state('');
  let saved = $state(false);
  let busy = $state<'' | 'picture' | 'banner'>('');
  let form = $state<ProfileFields>({ name: '', bio: '', telegram: '', x: '', discord: '', messages_from: 'everyone' });
  let bannerSrc = $state('');

  function updateImages(m: Me) {
    if (!me) return;
    me.picture = m.picture;
    if (me.banner === m.banner && bannerSrc) return;
    me.banner = m.banner;
    bannerSrc = '';
    if (m.banner && picture) picture(m.banner).then(v => {
      if (me?.banner === m.banner) bannerSrc = v;
    }).catch(() => { if (me?.banner === m.banner) problem = t('Couldn’t load the banner. Try refreshing your profile.'); });
  }
  async function load() {
    loading = true; problem = ''; signedOut = false;
    try {
      await writes.get(service);
      me = await service.request({ kind: 'me' });
      form = { name: me.name ?? '', bio: me.bio ?? '', telegram: me.contact?.telegram ?? '', x: me.contact?.x ?? '',
        discord: me.contact?.discord ?? '', messages_from: me.messages_from ?? 'everyone' };
      updateImages(me);
    } catch (e) { signedOut = e === 'signed-out'; problem = t(settingsProblem(e)); }
    finally { loading = false; }
  }
  onMount(() => { void load(); });

  // The last save can finish after unmount, when derived values no longer update.
  const nameOk = () => /^[A-Za-z0-9_]{3,20}$/.test(form.name.trim());
  const changed = () => !!me && ((nameOk() && form.name.trim() !== me.name) || form.bio.trim() !== (me.bio ?? '')
    || form.telegram.trim() !== (me.contact?.telegram ?? '') || form.x.trim() !== (me.contact?.x ?? '')
    || form.discord.trim() !== (me.contact?.discord ?? '') || form.messages_from !== (me.messages_from ?? 'everyone'));

  let saving = $state(false);
  let saveError = $state('');
  let timer: ReturnType<typeof setTimeout> | undefined;
  let notice: ReturnType<typeof setTimeout> | undefined;
  let queued = false;
  let closed = false;

  function edited(event: Event) {
    saved = false;
    saveError = '';
    queued = false;
    clearTimeout(timer);
    timer = event instanceof InputEvent && event.isComposing ? undefined : setTimeout(save, 1500);
  }

  function leaveForm(event: FocusEvent & { currentTarget: HTMLFormElement }) {
    if (event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget)) return;
    if (timer) save();
  }

  function save() {
    clearTimeout(timer);
    timer = undefined;
    queued = true;
    if (!saving) writes.set(service, drain());
  }

  async function drain() {
    // Only one profile PUT at a time. Edits made during the request keep their own debounce.
    while (queued) {
      queued = false;
      saveError = '';
      saved = false;
      if (!me || !changed()) break;
      saving = true;
      // A partially typed name shouldn't block a privacy change or other valid edits.
      const profile = { ...form, name: nameOk() ? form.name : me.name };
      try {
        const result = await service.request({ kind: 'save_profile', viewer: me.id, profile });
        // Picture uploads can finish independently. Only merge the fields this request saved.
        me.name = result.name;
        me.bio = result.bio;
        me.contact = result.contact;
        me.messages_from = result.messages_from;
        for (const key of ['telegram', 'x', 'discord'] as const) {
          if (form[key] === profile[key]) form[key] = result.contact?.[key] ?? '';
        }
        onSaved?.();
        if (!closed && !changed() && nameOk()) {
          saved = true;
          clearTimeout(notice);
          notice = setTimeout(() => { saved = false; }, 1800);
        }
      } catch (e) {
        if (!timer && !queued && changed()) saveError = e === 'refused'
          ? t('Orien Network didn’t accept that. The username may be taken.') : t(settingsProblem(e));
      }
    }
    saving = false;
  }

  onDestroy(() => {
    closed = true;
    clearTimeout(notice);
    if (timer) save();
  });

  let input = $state<HTMLInputElement>();
  let target: 'picture' | 'banner' = 'picture';
  function pick(which: 'picture' | 'banner') { target = which; input?.click(); }
  async function chosen() {
    const file = input?.files?.[0];
    if (input) input.value = '';
    if (!file || !me || busy) return;
    saved = false;
    const issue = pictureProblem(file);
    if (issue) { problem = t(issue); return; }
    busy = target; problem = '';
    try {
      const data = await readPicture(file);
      updateImages(await service.request({ kind: 'picture', viewer: me.id, data, banner: target === 'banner' }));
      onSaved?.();
    } catch (e) { problem = e === 'refused' ? t('That picture couldn’t be used.') : t(settingsProblem(e)); }
    finally { busy = ''; }
  }
  async function removeBanner() {
    if (!me || busy) return;
    busy = 'banner'; problem = ''; saved = false;
    try { updateImages(await service.request({ kind: 'remove_banner', viewer: me.id })); onSaved?.(); }
    catch (e) { problem = t(settingsProblem(e)); }
    finally { busy = ''; }
  }
</script>

<input type="file" accept={pictureTypes} hidden bind:this={input} onchange={chosen}/>
{#if loading && !me}<p class="dim">{t('Loading your profile…')}</p>
{:else if signedOut}
  <SignIn {service} onSignedIn={() => { onSaved?.(); void load(); }}/>
{:else if !me}
  <p class="problem" role="alert">{problem}</p>
  <button class="action" onclick={load}>{t('Try again')}</button>
{:else}
  <div class="faces">
    <button class="banner" aria-label={t('Change banner')} disabled={!!busy} onclick={() => pick('banner')}>
      {#if bannerSrc}<img src={bannerSrc} alt=""/>{/if}
      <span class="cam">{busy === 'banner' ? '…' : ''}<Camera size={15}/></span>
    </button>
    <button class="face" aria-label={t('Change picture')} disabled={!!busy} onclick={() => pick('picture')}>
      {#key me.picture}<Avatar name={me.name} file={me.picture} load={picture} size={76}/>{/key}
      <span class="cam"><Camera size={14}/></span>
    </button>
    {#if me.banner}<button class="link remove" disabled={!!busy} onclick={removeBanner}>{t('Remove banner')}</button>{/if}
  </div>

  <form oninput={edited} onfocusout={leaveForm} onsubmit={event => { event.preventDefault(); save(); }}>
    <label>{t('Username')}
      <input class="field" maxlength="20" spellcheck="false" autocomplete="off" autocapitalize="off" bind:value={form.name}/>
      <small class:bad={!nameOk()}>{t('3 to 20 letters, numbers or _')}</small>
    </label>
    <label>{t('About you')}
      <textarea use:autoGrow={form.bio} class="field" rows="4" maxlength="1000" bind:value={form.bio}></textarea>
    </label>
    {#if community}<Featured client={community} viewer={me.id}/>{/if}
    <h3>{t('Socials')}</h3>
    <p class="dim">{t('Show your accounts on your profile, if you like. Everyone can see them.')}</p>
    <div class="socials">
      <label>Telegram<input class="field" maxlength="64" placeholder={t('Username')} spellcheck="false" bind:value={form.telegram}/></label>
      <label>X<input class="field" maxlength="64" placeholder={t('Username')} spellcheck="false" bind:value={form.x}/></label>
      <label>Discord<input class="field" maxlength="64" placeholder={t('Username')} spellcheck="false" bind:value={form.discord}/></label>
    </div>
    <div class="privacy">
      <span>{t('Who can message you')}</span>
      <Dropdown label={t('Who can message you')} value={form.messages_from} onchange={value => { form.messages_from = value; save(); }}
        options={[
          { value: 'everyone', label: t('Everyone') },
          { value: 'talked', label: t("People you've talked with") },
          { value: 'nobody', label: t('No one') },
        ]}/>
    </div>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    {#if saveError}
      <div class="go">
        <span class="problem" role="alert">{saveError}</span>
        <button type="button" class="link" onclick={save}>{t('Try again')}</button>
      </div>
    {:else}
      <span class="dim" role="status">{saving ? t('Saving…') : saved ? t('Saved') : ''}</span>
    {/if}
  </form>
{/if}

<style>
  .dim { color: var(--dim); line-height: 1.5; margin: 0 0 12px; }
  .problem { color: var(--danger, #e5675d); }
  .faces { display: grid; grid-template-columns: auto 1fr; gap: 12px 18px; align-items: center; margin-bottom: 18px; }
  .banner { grid-column: 1 / -1; position: relative; display: block; width: 100%; aspect-ratio: 3 / 1; border-radius: 6px; overflow: hidden; border: 1px solid var(--stroke);
    background: linear-gradient(120deg, color-mix(in srgb, var(--accent) 22%, var(--surface)), var(--surface)); }
  .banner img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .cam { position: absolute; display: grid; place-items: center; width: 30px; height: 30px; border-radius: 50%; background: #000a; color: #fff; }
  .banner .cam { top: 10px; right: 10px; }
  .face { position: relative; border-radius: 50%; padding: 0; border: 3px solid var(--background); background: var(--background); }
  .face:has(> :global(.look-frame)) { border-color: transparent; background: transparent; }
  .face :global(.face) { border-radius: 50%; overflow: hidden; }
  .face .cam { right: -4px; bottom: -2px; width: 26px; height: 26px; z-index: 3; }
  .remove { justify-self: end; color: var(--dim); font-size: 12px; }
  .remove:hover { color: var(--ink); }
  form { display: flex; flex-direction: column; gap: 16px; }
  label, .privacy { display: flex; flex-direction: column; gap: 7px; font-weight: 520; color: var(--ink); }
  label small { font-weight: 400; color: var(--dim); font-size: 12px; }
  label small.bad { color: var(--danger, #e5675d); }
  h3 { margin: 10px 0 -8px; font-size: 14px; font-weight: 580; }
  .socials { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
  .field { min-width: 0; width: 100%; color: var(--ink); background: var(--background); padding: 8px 10px; border: 1px solid var(--stroke); border-radius: 6px; font: inherit; font-weight: 400; }
  .field:focus { outline: none; border-color: var(--accent); }
  .privacy { max-width: 280px; }
  .go { display: flex; align-items: center; gap: 12px; }
  @media (max-width: 720px) { .socials { grid-template-columns: 1fr; } }
  /* iPhone: the picture sits on the banner's edge, as on the profile page;
     the menu runs the full width. */
  :global(.phone) .faces { gap: 0 14px; margin-bottom: 20px; }
  :global(.phone) .face { margin-top: -38px; margin-left: 12px; }
  :global(.phone) .remove { align-self: start; margin-top: 8px; min-height: 36px; }
  :global(.phone) .privacy { max-width: none; }
  :global(.phone) .go { flex-direction: column; align-items: stretch; gap: 8px; text-align: center; }
</style>
