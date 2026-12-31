<script lang="ts">
  let { stamp }: { stamp: {
    label: string; date?: string; caption?: string; ink: string; square: boolean; drawing: string;
  } } = $props();
  const id = $props.id();
</script>

<svg aria-hidden="true" viewBox="0 0 140 140" font-family="ui-monospace,monospace" font-weight="bold"
  stroke="currentColor" fill="none" color={stamp.ink}>
  {#if stamp.square}
    <rect x="5" y="14" width="130" height="112" rx="15" stroke-width="3.4"/>
    <rect x="10" y="19" width="120" height="102" rx="11" stroke-width="1.2"/>
    <path d="M11 42H129M11 99H129"/>
    <g stroke="none" fill="currentColor" text-anchor="middle">
      <text x="70" y="36" font-size="14" letter-spacing="1.6">{stamp.label}</text>
      <text x="70" y="115" font-size="12" letter-spacing="1">{stamp.caption ?? stamp.date}</text>
    </g>
  {:else}
    <circle cx="70" cy="70" r="65" stroke-width="3.3"/>
    <circle cx="70" cy="70" r="60"/>
    <circle cx="70" cy="70" r="42" stroke-dasharray="2 2"/>
    <path id="{id}-top" stroke="none" d="M20 71A50 50 0 0 1 120 71"/>
    <path id="{id}-bottom" stroke="none" d="M15 70A55 55 0 0 0 125 70"/>
    <g stroke="none" fill="currentColor" text-anchor="middle">
      <text font-size="14" letter-spacing="2.1"><textPath href="#{id}-top" startOffset="50%">{stamp.label}</textPath></text>
      <text font-size="12" letter-spacing="1.2"><textPath href="#{id}-bottom" startOffset="50%">{stamp.caption ?? stamp.date}</textPath></text>
      <path d="M19 66l2 5 5 2-5 2-2 5-2-5-5-2 5-2ZM121 66l2 5 5 2-5 2-2 5-2-5-5-2 5-2Z"/>
    </g>
  {/if}
  <g stroke-width="2.35" stroke-linejoin="round" stroke-linecap="round"
    transform={stamp.square ? 'translate(10 16) scale(.86)' : undefined}>
    <!-- Only static illustrations bundled with the app. Never insert user content here. -->
    {@html stamp.drawing}
  </g>
</svg>

<style>
  svg { display:block; width:100%; aspect-ratio:1; }
</style>
