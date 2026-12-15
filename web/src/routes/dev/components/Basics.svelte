<script lang="ts">
  import Badge from '../../../lib/components/Badge.svelte';
  import Button from '../../../lib/components/Button.svelte';
  import Card from '../../../lib/components/Card.svelte';
  import Chip from '../../../lib/components/Chip.svelte';
  import Cover from '../../../lib/components/Cover.svelte';
  import FavoriteHeart from '../../../lib/components/FavoriteHeart.svelte';
  import Icon from '../../../lib/components/Icon.svelte';
  import { icons, type IconName } from '../../../lib/components/icons';
  import StarRating from '../../../lib/components/StarRating.svelte';
  import { toast } from '../../../lib/components/toast.svelte';

  const genres = ['All', 'Electronic', 'Rock', 'Jazz'];
  let genre = $state('All');
  let rating = $state(3);
  let favorite = $state(false);
  let playing = $state(false);
</script>

<section aria-labelledby="basics">
  <h2 id="basics">Buttons, chips and badges</h2>
  <div class="row">
    <Button variant="primary" icon="play" onclick={() => toast('Primary')}>Play</Button>
    <Button variant="primary" size="lg" icon="play">Play large</Button>
    <Button icon="shuffle">Shuffle</Button>
    <Button variant="ghost">Ghost</Button>
    <Button variant="icon" icon="more" label="More actions" />
    <Button disabled>Disabled</Button>
  </div>
  <div role="group" aria-label="Filter by genre" class="row">
    {#each genres as g, i (g)}
      <Chip pressed={genre === g} count={(i + 1) * 7} onclick={() => (genre = g)}>{g}</Chip>
    {/each}
    <Badge>SMART</Badge>
  </div>
  <ul class="icons" aria-label="Icons">
    {#each Object.keys(icons) as name (name)}
      <li title={name}><Icon name={name as IconName} /></li>
    {/each}
  </ul>
</section>

<section aria-labelledby="media">
  <h2 id="media">Covers, cards and ratings</h2>
  <div class="row covers">
    <Cover seed="Neon Tide" size="small" />
    <Cover seed="Lettere dal Nord" size="medium" />
    <Cover seed="Low Orbit" size="large" />
  </div>
  <div class="cards">
    <Card
      title="Neon Tide"
      subtitle="Halcyon Drive · 2024"
      href="#neon-tide"
      playLabel={playing ? 'Pause Neon Tide' : 'Play Neon Tide'}
      {playing}
      onplay={() => (playing = !playing)}
    />
    <Card title="Glasshouse" subtitle="Ivo Petrenko Trio · 2022" href="#glasshouse" />
  </div>
  <div class="row">
    <StarRating
      bind:value={rating}
      label="Album rating"
      starLabel={(n) => (n === 1 ? '1 star' : `${n} stars`)}
    />
    <output class="num">Rating: {rating}</output>
    <FavoriteHeart bind:pressed={favorite} label="Favorite" />
  </div>
</section>

<style>
  .icons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--text-3);
  }

  .covers {
    align-items: flex-end;
  }

  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(188px, 1fr));
    gap: var(--space-8) var(--space-6);
    max-width: 640px;
  }
</style>
