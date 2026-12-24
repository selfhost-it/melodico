<script lang="ts">
  import { resolve } from '$app/paths';
  import { m } from '../paraglide/messages';
  import { similarAuthors, type Match } from './author';
  import type { Author } from './authors';
  import AuthorPortrait from './AuthorPortrait.svelte';
  let { author, matches }: { author: Author; matches: Match[] } = $props();
  const others = $derived(similarAuthors(matches));
</script>

{#if others.length}
  <section aria-labelledby="similar-title">
    <h2 id="similar-title">{m.artist_similar()}</h2>
    <p>{m.author_similar_note({ genres: author.genres.join(', ') })}</p>
    <ul>
      {#each others as { author: other, count } (other.id)}
        <li>
          <a href={resolve('/(app)/authors/[id]', { id: String(other.id) })}>
            <div><AuthorPortrait author={other} /></div>
            <strong>{other.name}</strong>
            <span>{m.authors_books_count({ count })}</span>
          </a>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  p {
    margin: 6px 0 16px;
    color: var(--text-muted);
    font-size: 14px;
    overflow-wrap: anywhere;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 28px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  a {
    display: block;
    text-align: center;
    width: 140px;
    font-size: 14px;
  }
  div {
    position: relative;
    aspect-ratio: 1;
    border-radius: 50%;
  }
  strong {
    display: block;
    font-weight: 600;
    overflow-wrap: anywhere;
    margin-top: 10px;
  }
  a:hover strong {
    text-decoration: underline;
  }
  span {
    color: var(--text-muted);
    font-size: 12px;
  }
</style>
