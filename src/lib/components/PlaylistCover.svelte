<script lang="ts">
  import { coverUrl } from "../format";
  import Icon from "./Icon.svelte";

  interface Props {
    customCover?: string | null;
    covers: string[];
    alt?: string;
    iconSize?: number;
  }

  let { customCover = null, covers, alt = "", iconSize = 44 }: Props = $props();
</script>

<div class="pl-cover-root">
  {#if customCover}
    <img class="single" src={coverUrl(customCover)} {alt} />
  {:else if covers.length === 0}
    <div class="empty"><Icon name="queue" size={iconSize} /></div>
  {:else if covers.length === 1}
    <img class="single" src={coverUrl(covers[0])} {alt} />
  {:else if covers.length === 2}
    <div class="collage-2">
      {#each covers.slice(0, 2) as cp}
        <img src={coverUrl(cp)} alt="" />
      {/each}
    </div>
  {:else if covers.length === 3}
    <div class="collage-3">
      <img class="lead" src={coverUrl(covers[0])} alt="" />
      <img src={coverUrl(covers[1])} alt="" />
      <img src={coverUrl(covers[2])} alt="" />
    </div>
  {:else}
    <div class="collage-4">
      {#each covers.slice(0, 4) as cp}
        <img src={coverUrl(cp)} alt="" />
      {/each}
    </div>
  {/if}
</div>

<style>
  .pl-cover-root {
    width: 100%;
    height: 100%;
    background: var(--bg-subtle);
    overflow: hidden;
  }

  img {
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    object-fit: cover;
    display: block;
  }

  .empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .collage-2 {
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr;
  }

  .collage-3 {
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr 1fr;
  }

  .collage-3 .lead {
    grid-row: 1 / 3;
  }

  .collage-4 {
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr 1fr;
  }
</style>
