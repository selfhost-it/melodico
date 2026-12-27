<script lang="ts">
  import { Select } from 'bits-ui';
  import Icon from '../components/Icon.svelte';
  import { formatClock } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { deltaOf, type DeezerTrack, type FileMatch, type Row } from './matching';

  /**
   * The choice of the track of Deezer for a file: every track of the album, with its
   * duration against the file and the file that already has it, then "Non importare il titolo".
   * `usedBy` gives the file of each track taken.
   */
  let {
    row,
    tracks,
    usedBy,
    onpick
  }: {
    row: Row;
    tracks: DeezerTrack[];
    usedBy: Map<number, FileMatch>;
    onpick: (track: number | null) => void;
  } = $props();

  const id = $props.id();
  const NONE = 'none';
  const labelOf = (track: DeezerTrack) => `${tracks.indexOf(track) + 1}. ${track.title}`;
  const items = $derived([
    ...tracks.map((t) => ({ value: String(t.id), label: labelOf(t) })),
    { value: NONE, label: m.deezer_pick_none() }
  ]);
  const value = $derived(row.track ? String(row.track.id) : NONE);

  function change(next: string) {
    if (next !== value) onpick(next === NONE ? null : Number(next));
  }
</script>

<Select.Root type="single" {value} {items} onValueChange={change}>
  <Select.Trigger class="track-pick" aria-labelledby="{id}-label {id}-value">
    <span id="{id}-label" class="visually-hidden">{m.deezer_pick({ file: row.file.name })}</span>
    <span id="{id}-value" class={['value', { empty: !row.track }]}>
      {row.track ? labelOf(row.track) : m.deezer_pick_placeholder()}
    </span>
    {#if row.track}<span class="dur num">{formatClock(row.track.duration)}</span>{/if}
    <Icon name="chevron-down" size={14} />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content class="menu pick-menu" sideOffset={6}>
      <Select.Viewport>
        {#each tracks as track (track.id)}
          {@const user = usedBy.get(track.id)}
          <Select.Item class="menu-item" value={String(track.id)} label={labelOf(track)}>
            {#snippet children({ selected })}
              <span class="menu-text">
                {labelOf(track)}
                {#if user && user.track_id !== row.file.track_id}
                  <span class="menu-hint">{m.deezer_pick_used({ file: user.name })}</span>
                {/if}
              </span>
              <span class="menu-hint num">
                {formatClock(track.duration)} · {deltaOf(row.file.duration, track.duration)}
              </span>
              {#if selected}<Icon name="check" size={16} />{/if}
            {/snippet}
          </Select.Item>
        {/each}
        <Select.Item class="menu-item" value={NONE} label={m.deezer_pick_none()}>
          {#snippet children({ selected })}
            <span class="menu-text">
              {m.deezer_pick_none()}
              <span class="menu-hint">{m.deezer_pick_none_note()}</span>
            </span>
            {#if selected}<Icon name="check" size={16} />{/if}
          {/snippet}
        </Select.Item>
      </Select.Viewport>
    </Select.Content>
  </Select.Portal>
</Select.Root>

<style>
  /* Global, since Bits UI renders the button: the name belongs to this component alone. */
  :global(.track-pick) {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 40px;
    padding: 0 10px 0 12px;
    border: 1px solid var(--white-14);
    border-radius: 10px;
    background: var(--surface-field);
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-md);
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }

  :global(.pick-menu) {
    max-height: 300px;
  }

  .value {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .value.empty {
    color: var(--text-subtle);
  }

  .dur {
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 500;
  }
</style>
