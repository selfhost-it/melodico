<script lang="ts">
  import { resolve } from '$app/paths';
  import { onDestroy } from 'svelte';
  import { queryClient } from '../api/queries';
  import { booksKey } from '../audiobooks/api';
  import { cover, percent, remaining } from '../audiobooks/format';
  import { appBook } from '../audiobooks/player.svelte';
  import type { Audiobook } from '../audiobooks/types';
  import Cover from '../components/Cover.svelte';
  import { m } from '../paraglide/messages';
  import { bookStats } from './home';
  import RowCard from './RowCard.svelte';

  let { book }: { book: Audiobook } = $props();
  const source = appBook();
  const active = $derived(source.detail?.book.id === book.id);
  const playing = $derived(active && source.playing);
  const stats = $derived(bookStats(book, playing ? source : undefined));
  const chapter = $derived(m.book_player_chapter({ n: stats.number, total: book.chapter_count }));
  const timeLeft = $derived(remaining(stats.remaining, source.preferences.speedFor(book)));
  let loading = false;
  let disposed = false;
  onDestroy(() => (disposed = true));

  async function playBook(id: number) {
    if (loading) return;
    if (active && source.playing) return source.pause();
    loading = true;
    try {
      await source.load(id, undefined, (fresh) => {
        if (disposed || book.id !== id) return false;
        if (fresh.status === 'in_progress') return true;
        void queryClient.invalidateQueries({ queryKey: booksKey });
        return false;
      });
    } finally {
      loading = false;
    }
  }
</script>

<RowCard
  label={m.home_resume_book()}
  title={book.title}
  href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}
  details={chapter + ' · ' + timeLeft}
  blend="60%"
  playLabel={playing
    ? m.action_pause({ title: book.title })
    : m.home_resume_play({ title: book.title })}
  {playing}
  onclick={() => void playBook(book.id)}
>
  {#snippet art()}<Cover src={cover(book, 256)} seed={book.title} />{/snippet}
  {#snippet aside()}<span class="num">{percent(book, stats.position)}%</span>{/snippet}
</RowCard>
