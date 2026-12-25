<script lang="ts">
  // Whiteboard-style tally marks: groups of five, the fifth struck through.
  let { count, color, height = 16 }: { count: number; color: string; height?: number } = $props();

  const groups = $derived(
    Array.from({ length: Math.ceil(count / 5) }, (_, i) => Math.min(5, count - i * 5))
  );
</script>

<span class="tally" style="color: {color}">
  {#each groups as n}
    <svg
      width={(n === 5 ? 19 : Math.min(n, 4) * 4) * (height / 16)}
      {height}
      viewBox="0 0 {n === 5 ? 19 : Math.min(n, 4) * 4} 16"
      aria-hidden="true"
    >
      {#each { length: Math.min(n, 4) } as _, i}
        <line x1={(n === 5 ? 3.5 : 2) + i * 4} x2={(n === 5 ? 3.5 : 2) + i * 4} y1="2" y2="14" />
      {/each}
      {#if n === 5}<line x1="1.5" y1="12.5" x2="17.5" y2="3.5" />{/if}
    </svg>
  {/each}
</span>

<style>
  .tally {
    display: inline-flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 2px 4px;
    vertical-align: middle;
  }

  line {
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }
</style>
