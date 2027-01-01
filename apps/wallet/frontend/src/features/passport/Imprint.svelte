<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import Mark from '../../components/Mark.svelte';

  let { ink, finish, children }: { ink: string; finish(): void; children: Snippet } = $props();

  // Wait for the leaf to turn before contact. Leaving the page cancels
  // the receipt so an interrupted impression can be seen again.
  onMount(() => {
    const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
    const timer = setTimeout(finish, reduced ? 120 : 1210);
    return () => clearTimeout(timer);
  });
</script>

<span class="impression" style:--dye={ink}>
  <span class="print">{@render children()}</span>
  <span class="block" aria-hidden="true">
    <span class="grip"><Mark size={22}/></span>
  </span>
  <svg class="flecks" aria-hidden="true" viewBox="-80 -80 160 160" fill={ink}>
    {#each [5, 31, 58, 82, 115, 147, 177, 209, 235, 261, 293, 327] as angle, i}
      <g transform="rotate({angle})">
        <circle cx={54+i%4*3} r={i%2 ? 1 : 1.65}/>
        <circle cx={63+i%3*4} cy="4" r=".85"/>
        {#if i%3 === 0}<path d="M60-4l8-2-7 4Z"/>{/if}
      </g>
    {/each}
  </svg>
</span>

<style>
  .impression,.print { display:block; position:relative; width:100%; }
  .block,.flecks { display:none; pointer-events:none; }
  @media (prefers-reduced-motion:no-preference) {
    .print { animation:absorb .55s .59s both; }
    .block { display:grid; place-items:center; position:absolute; inset:4%; border-radius:50%;
      background:radial-gradient(circle,#673818 29%,#351b0f 30%,#b57c43 33%,#f5cf87 37%,#80532d 40%,#3c2215 42%,#74401f 47%,#ae713a 57%,#663517 60%,#f0c17e 61%,#9f652a 63%,#482513 65%);
      border:2px solid #482719; box-shadow:inset 2px 3px 3px #fff5,0 3px #2d150c,0 5px 0 var(--dye);
      animation:strike .83s .30s both; }
    .grip { display:grid; place-items:center; width:51%; aspect-ratio:1; border-radius:50%; color:#ffda92;
      background:radial-gradient(circle at 35% 25%,#ae693a,#5b2c18 48%,#2b130e 80%); border:1px solid #d9a967;
      box-shadow:0 6px 6px #240d08a6,inset 1px 2px 4px #ffdfa362,inset 0 0 0 3px #391f10; }
    .flecks { display:block; width:145%; position:absolute; inset:-22.5%; animation:scatter .43s .58s ease-out both; }
    @keyframes strike {
      0% { opacity:0; transform:translate(10%,-32%) scale(1.46) rotate(11deg); filter:drop-shadow(0 20px 9px #25140566); }
      14% { opacity:1; animation-timing-function:cubic-bezier(.55,.05,.92,.5); }
      36% { transform:translateY(-3%) scale(.97); filter:drop-shadow(0 1px 1px #25140588); }
      45% { opacity:1; transform:translateY(-4%) scale(1); }
      70%,100% { opacity:0; transform:translate(-5%,-27%) scale(1.35) rotate(-6deg); filter:drop-shadow(0 18px 9px #25140555); }
    }
    @keyframes absorb {
      0% { opacity:0; transform:scale(.95); }
      6% { opacity:1; filter:brightness(.52) saturate(1.4) blur(.45px); }
      25% { transform:scale(1.018); }
      100% { transform:scale(1); filter:none; }
    }
    @keyframes scatter {
      0% { opacity:0; transform:scale(.57); }
      18% { opacity:.85; }
      100% { opacity:0; transform:scale(1.1); }
    }
  }
</style>
