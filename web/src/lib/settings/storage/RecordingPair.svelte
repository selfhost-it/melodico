<script lang="ts">
  import { m } from '../../paraglide/messages';
  import { streamUrl, support } from '../../player/stream';
  import { comparisons, type Row } from './recordings';

  let {
    row,
    busy,
    expanded,
    decision = $bindable(),
    preview = $bindable()
  }: {
    row: Row;
    busy: boolean;
    expanded: boolean;
    decision: boolean | undefined;
    preview: number | undefined;
  } = $props();

  const fields = $derived(comparisons(row).sort((a, b) => Number(b.differs) - Number(a.differs)));
  const options = $derived([
    { value: true, label: m.recordings_same() },
    { value: false, label: m.recordings_different() },
    { value: undefined, label: m.recordings_later() }
  ]);
  const context = $derived(row.current.path);
  const changed = $derived(
    fields
      .filter((f) => f.differs)
      .map((f) => (open ? f.label : [f.label, f.saved, '→', f.current].join(' ')))
      .join(' · ')
  );
  const name = $props.id();
  let open = $state(false);
  let audio = $state<HTMLAudioElement>();
  $effect(() => {
    const element = audio;
    return () => {
      if (element?.hasAttribute('src')) {
        element.pause();
        element.removeAttribute('src');
        element.load();
      }
    };
  });
  function listen() {
    if (!audio) return;
    preview = row.track_id;
    audio.src = streamUrl(row.track_id, support(audio));
    void audio.play().catch(() => {
      /* The browser controls remain available. */
    });
  }
  $effect(() => {
    if (audio && preview !== row.track_id && audio.hasAttribute('src')) {
      audio.pause();
      audio.removeAttribute('src');
      audio.load();
    }
  });
</script>

<div class="pair">
  <details
    open={expanded}
    ontoggle={(event) => {
      open = event.currentTarget.open;
      if (!open && preview === row.track_id) preview = undefined;
    }}
  >
    <summary>
      <bdi>{context}</bdi>
      <span>{changed || m.recordings_identity()}</span>
    </summary>
    {#if open}
      {#if !row.can_confirm}<p>{m.recordings_blocked()}</p>
      {:else if row.reasons.includes('multiple')}<p>{m.recordings_multiple()}</p>
      {:else if changed && row.reasons.includes('identity')}<p>{m.recordings_identity()}</p>{/if}
      <table aria-label={context}>
        <thead>
          <tr>
            <td></td><th scope="col">{m.recordings_saved()}</th><th scope="col">
              {m.recordings_current()}
            </th>
          </tr>
        </thead>
        <tbody>
          {#each fields as field (field.key)}
            <tr class:differs={field.differs}>
              <th scope="row">{field.label}</th><td><bdi>{field.saved}</bdi></td><td>
                <bdi>{field.current}</bdi>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
      <div class="listen">
        <button type="button" class="btn btn-ghost" onclick={listen} disabled={busy}>
          {m.recordings_listen()}
        </button>
        <audio
          bind:this={audio}
          aria-label={context}
          controls
          preload="none"
          hidden={preview !== row.track_id}
        ></audio>
      </div>
    {/if}
  </details>
  <fieldset disabled={busy} aria-label={context}>
    {#each options as option (option.label)}
      <label class:selected={decision === option.value && decision !== undefined}>
        <input
          type="radio"
          {name}
          disabled={option.value === true && !row.can_confirm}
          checked={decision === option.value}
          onchange={() => (decision = option.value)}
        />
        {option.label}
      </label>
    {/each}
  </fieldset>
</div>

<style>
  .pair {
    padding: 8px 14px;
    overflow-wrap: anywhere;
  }
  .pair:not(:first-child) {
    border-top: 1px solid var(--white-12);
  }
  summary {
    cursor: pointer;
    padding: 10px 0;
    font-weight: 600;
    min-height: 44px;
  }
  summary span {
    margin-left: 8px;
    font-size: var(--font-size-sm);
    font-weight: 400;
    color: var(--text-muted);
  }
  table {
    width: 100%;
    table-layout: fixed;
    border-spacing: 0;
    font-size: var(--font-size-md);
    background: var(--white-04);
    border-radius: 10px;
  }
  th,
  td {
    font-weight: 400;
    padding: 6px 10px;
    text-align: left;
    vertical-align: top;
    color: var(--text-muted);
  }
  tr > :first-child {
    width: 24%;
  }
  thead th {
    font-size: var(--font-size-sm);
  }
  tbody tr > * {
    border-top: 1px solid var(--white-06);
  }
  .differs > * {
    color: var(--text);
    font-weight: 600;
    background: var(--white-04);
  }
  fieldset,
  .listen {
    border: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
    align-items: center;
    margin: 0;
    padding: 0;
    min-width: 0;
  }
  audio {
    max-width: 100%;
    height: 40px;
  }
  p {
    margin: 0 0 10px;
  }
  label {
    cursor: pointer;
    min-height: 44px;
    display: flex;
    gap: 8px;
    align-items: center;
    font-size: var(--font-size-md);
    color: var(--text-2);
  }
  input {
    accent-color: var(--accent);
    width: 18px;
    height: 18px;
    margin: 0;
  }
  label.selected {
    color: var(--text);
    font-weight: 600;
  }
  label:has(input:disabled) {
    cursor: default;
    color: var(--text-muted);
  }
  @media (max-width: 600px) {
    .pair {
      padding: 8px 10px;
    }
    summary span {
      display: block;
      margin: 4px 0 0;
    }
    th,
    td {
      padding: 6px 4px;
    }
    fieldset {
      display: grid;
      gap: 0;
    }
  }
</style>
