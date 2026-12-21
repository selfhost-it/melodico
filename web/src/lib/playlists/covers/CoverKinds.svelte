<script lang="ts">
  import { RadioGroup } from 'bits-ui';
  import { m } from '../../paraglide/messages';
  import type { Kind, Availability } from './panel';
  import Unavailable from './Unavailable.svelte';
  let {
    src,
    available,
    admin,
    pick
  }: { src: Kind; available: Availability; admin: boolean; pick: (src: Kind) => void } = $props();
  const options = [
    { kind: 'auto', label: m.cover_kind_auto, hint: m.cover_kind_auto_hint },
    { kind: 'upload', label: m.cover_kind_upload, hint: m.cover_kind_upload_hint },
    { kind: 'ai', label: m.cover_kind_ai, hint: m.cover_kind_ai_hint }
  ] as const;
</script>

<RadioGroup.Root
  class="cover-kinds"
  aria-label={m.cover_kinds()}
  orientation="vertical"
  value={src}
  onValueChange={(v) => pick(v as Kind)}
>
  {#each options as option (option.kind)}
    {@const ai = option.kind === 'ai'}
    {@const disabled = ai && available !== 'available'}
    {@const description = `cover-hint-${option.kind}`}
    <div class="kind" class:selected={src === option.kind}>
      <RadioGroup.Item value={option.kind} class="source" {disabled} aria-describedby={description}>
        <span class="ring"></span><span>{option.label()}</span>{#if ai}<span class="paid">
            {m.cover_kind_ai_paid()}
          </span>{/if}
      </RadioGroup.Item>
      <div id={description}>
        {#if disabled}<Unavailable {available} {admin} />{:else}{option.hint()}{/if}
      </div>
    </div>
  {/each}
</RadioGroup.Root>

<style>
  :global(.cover-kinds) {
    display: grid;
    gap: 8px;
  }
  .kind {
    position: relative;
    padding: 12px 14px;
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 14px;
    transition:
      border-color 0.15s,
      background 0.15s;
  }
  .kind.selected {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 7%, var(--surface-dialog));
  }
  .kind:hover:not(.selected) {
    border-color: rgba(255, 255, 255, 0.3);
  }
  .kind :global(.source) {
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    background: none;
    border: 0;
    color: var(--text);
    font: inherit;
    font-weight: 600;
    padding: 0;
  }
  .kind :global(.source)::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 14px;
    cursor: pointer;
  }
  .kind :global(.source:disabled)::after {
    content: none;
  }
  .kind :global(.source:focus-visible) {
    outline: none;
  }
  .kind:has(:focus-visible) {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }
  .kind > div {
    margin: 2px 0 0 34px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .ring {
    flex: none;
    box-sizing: content-box;
    width: 18px;
    height: 18px;
    border: 2px solid #5a5a66;
    border-radius: 50%;
    display: grid;
    place-items: center;
    margin-right: 4px;
  }
  .selected .ring {
    border-color: var(--accent);
  }
  .selected .ring::before {
    content: '';
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
  }
  .paid {
    display: inline-flex;
    align-items: center;
    min-height: 20px;
    padding: 0 8px;
    border-radius: 999px;
    background: rgba(255, 106, 61, 0.16);
    color: var(--danger-text);
    font-size: 11px;
    font-weight: 700;
  }
</style>
