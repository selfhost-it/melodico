<script lang="ts">
  import { m } from '../../paraglide/messages';
  import Icon from '../../components/Icon.svelte';
  import { formatNumber } from '../../i18n/format';
  import { coverWhen, coverImageUrl, type CoverImage, type Panel } from '../cover';
  import { imageLabel } from './panel';
  let {
    id,
    panel,
    image,
    busy,
    generating,
    now,
    pick,
    reuse,
    remove
  }: {
    id: number;
    panel: Panel;
    image?: CoverImage;
    busy: boolean;
    generating: boolean;
    now: Date;
    pick: (item: CoverImage) => void;
    reuse?: (description: string) => void;
    remove: (item: CoverImage) => void;
  } = $props();
</script>

<section>
  <div class="top">
    <h3>{m.cover_history_title()} <span>· {formatNumber(panel.images.length)}</span></h3>
    <span>{m.cover_history_hint()}</span>
  </div>
  {#if !panel.images.length && !generating}
    <p class="empty">{m.cover_history_empty()}</p>
  {:else}
    <ul aria-label={m.cover_history_list()}>
      {#if generating}<li class="creating" aria-label={m.cover_creating()}></li>{/if}
      {#each panel.images as item (item.id)}
        {@const active = item.id === panel.cover_id}
        {@const when = coverWhen(new Date(item.created_at * 1000), now)}
        <li>
          <button
            type="button"
            class="thumb"
            aria-label={imageLabel(item, when, active)}
            aria-pressed={image?.id === item.id}
            onclick={() => pick(item)}
          >
            <img loading="lazy" src={coverImageUrl(id, item, 256)} alt="" />
            <span class="badge">
              <Icon name={item.source === 'ai' ? 'sparkles' : 'upload'} size={12} />
            </span>
            {#if active}<span class="active">{m.cover_in_use()}</span>{/if}
          </button>
          <span>{when}</span>
        </li>
      {/each}
    </ul>
  {/if}
  {#if image}
    {@const active = image.id === panel.cover_id}
    <div class="details">
      {#if image.source === 'ai' && image.description}
        <p>
          <strong>{m.cover_used_description()}</strong>
          {m.cover_quoted({ text: image.description })}
        </p>
        {#if reuse}
          <button
            type="button"
            class="reuse"
            disabled={busy}
            onclick={() => reuse?.(image!.description!)}
          >
            <Icon name="reset" size={14} />{m.cover_reuse()}
          </button>
        {/if}
      {:else if image.source === 'upload' && image.name}
        <p><strong>{m.cover_uploaded_name()}</strong> {image.name}</p>
      {/if}
      <button
        type="button"
        class="remove"
        title={active ? m.cover_delete_in_use() : undefined}
        disabled={busy || active}
        onclick={() => remove(image!)}
      >
        <Icon name="trash" size={14} />{m.cover_delete()}
      </button>
    </div>
  {/if}
</section>

<style>
  section {
    border-top: 1px solid var(--white-08);
    padding: 20px 24px 22px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
    font-size: 12px;
    color: var(--text-subtle);
  }
  .top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  h3 {
    margin: 0;
    color: var(--text-3);
    font: 600 13px/1.45 var(--font-ui);
    letter-spacing: normal;
  }
  h3 span {
    color: var(--text-subtle);
    font-weight: 500;
  }
  p {
    margin: 0;
  }
  .empty {
    border: 1px dashed rgba(255, 255, 255, 0.14);
    border-radius: 12px;
    padding: 14px;
  }
  ul {
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(9, minmax(0, 1fr));
    gap: 12px;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    align-items: center;
    font-size: 11px;
    gap: 4px;
    text-align: center;
  }
  button {
    display: flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    padding: 0;
    cursor: pointer;
  }
  .thumb {
    width: 100%;
    aspect-ratio: 1;
    position: relative;
    border-radius: 10px;
    transition: transform 0.15s;
  }
  .thumb[aria-pressed='true'] {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .thumb:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: 3px;
  }
  @media (prefers-reduced-motion: no-preference) {
    .thumb:hover {
      transform: translateY(-2px);
    }
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: inherit;
  }
  .badge,
  .active {
    display: grid;
    place-items: center;
    position: absolute;
    border-radius: 999px;
    background: rgba(11, 11, 15, 0.75);
  }
  .badge {
    top: 5px;
    right: 5px;
    width: 22px;
    height: 22px;
  }
  .active {
    bottom: 5px;
    left: 5px;
    height: 18px;
    padding: 0 6px;
    font-size: 10px;
    font-weight: 700;
  }
  .details {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.03);
    color: var(--text-3);
    font-size: 13px;
  }
  .details p {
    flex: 1 1 270px;
    overflow-wrap: anywhere;
  }
  .details button {
    min-height: 32px;
    font-weight: 600;
  }
  .details button:disabled {
    color: var(--text-subtle);
    cursor: default;
  }
  .details button:hover:enabled {
    text-decoration: underline;
  }
  .reuse {
    color: var(--accent);
  }
  .remove {
    margin-left: auto;
    color: var(--danger-text);
  }
  @media (max-width: 859px) {
    ul {
      grid-template-columns: repeat(auto-fill, minmax(72px, 1fr));
    }
  }
  @media (max-width: 540px) {
    section {
      padding: 16px;
    }
  }
  .creating {
    width: 100%;
    aspect-ratio: 1;
    border-radius: 10px;
    align-self: start;
  }
</style>
