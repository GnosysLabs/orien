<script lang="ts">
  // A translated sentence with some of its values in bold, such as a name.
  // Each language puts {0}, {1} where its own word order wants them.
  let { text, values, bold = [] }: { text: string; values: string[]; bold?: number[] } = $props();
  const parts = $derived(text.split(/(\{\d+\})/).filter(Boolean).map(part => {
    const slot = /^\{(\d+)\}$/.exec(part);
    const index = slot ? Number(slot[1]) : -1;
    return { text: slot ? values[index] ?? '' : part, strong: bold.includes(index) };
  }));
</script>

{#each parts as part, i (i)}{#if part.strong}<b>{part.text}</b>{:else}{part.text}{/if}{/each}
