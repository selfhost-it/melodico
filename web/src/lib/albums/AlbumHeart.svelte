<script lang="ts">
  import { tick } from 'svelte';
  import { setFavorite, shown } from '../actions/userdata.svelte';
  import type { components } from '../api/schema';
  import FavoriteHeart from '../components/FavoriteHeart.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';

  let {
    album,
    grouped,
    tabindex
  }: {
    album: components['schemas']['AlbumCard'];
    grouped: boolean;
    tabindex: number;
  } = $props();

  const pressed = $derived(shown('album', album.id, 'favorite', album.favorite));
  let button: HTMLSpanElement;

  async function toggle(on: boolean) {
    const { id, title } = album;
    const position = grouped && button.closest('[data-index]');
    const saved = setFavorite('album', id, on);
    if (!position) return;
    // The virtual row stays in place. Focus its new title before a second Space
    // can toggle the album which has just taken this slot.
    await tick();
    position.querySelector<HTMLElement>('a:not([aria-hidden])')?.focus({ preventScroll: true });
    if (await saved)
      toast(on ? m.albums_favorite_added({ title }) : m.albums_favorite_removed({ title }));
  }
</script>

<span bind:this={button}>
  <FavoriteHeart
    {pressed}
    {tabindex}
    label={pressed
      ? m.action_favorite_remove({ title: album.title })
      : m.action_favorite_add({ title: album.title })}
    onchange={(on) => void toggle(on)}
  />
</span>

<style>
  span {
    display: contents;
  }
</style>
