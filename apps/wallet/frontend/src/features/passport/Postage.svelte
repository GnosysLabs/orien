<script lang="ts">
  import Mark from '../../components/Mark.svelte';

  let { size = 17 }: { size?: number } = $props();
</script>

<span aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'}>
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round">
    <path d="M2 2{'q2.5 3 5 0'.repeat(4)}{'q-3 2.5 0 5'.repeat(4)}{'q-2.5-3-5 0'.repeat(4)}{'q3-2.5 0-5'.repeat(4)}Z"/>
  </svg>
  <Mark size={size * .55}/>
</span>

<style>
  span { position:relative; display:grid; place-items:center; }
  svg { position:absolute; inset:0; width:100%; height:100%; }
</style>
