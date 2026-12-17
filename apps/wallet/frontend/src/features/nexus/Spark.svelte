<script lang="ts">
  let { values, tall = false, neutral = false }: { values: number[]; tall?: boolean; neutral?: boolean } = $props();
  const id = $props.id();
  const min = $derived(Math.min(...values));
  const range = $derived(Math.max(...values) - min);
  const rising = $derived(values[values.length - 1]! >= values[0]!);
  const points = $derived(values.map((v, i) =>
    (100 * i / (values.length - 1)) + ',' + (range ? 37 - 34 * (v - min) / range : 20)).join(' '));
</script>

{#if values.length > 1}
  <svg class:tall class:gain={!neutral && rising} class:loss={!neutral && !rising} aria-hidden="true" viewBox="0 0 100 40" preserveAspectRatio="none">
    {#if tall}
      <defs><linearGradient id={id} x2="0" y2="1">
        <stop stop-color="currentColor" stop-opacity=".23"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/>
      </linearGradient></defs>
      <polygon points={'0,40 ' + points + ' 100,40'} fill={'url(#' + id + ')'}/>
    {/if}
    <polyline {points} stroke="currentColor" stroke-width={tall ? 1.5 : 1.1} vector-effect="non-scaling-stroke" fill="none" stroke-linejoin="round"/>
  </svg>
{:else if !tall}—{/if}
<style>
  svg { display:block; width:100%; height:21px; }
  .tall { height:clamp(53px, 9vh, 105px); margin:12px 0; }
</style>
