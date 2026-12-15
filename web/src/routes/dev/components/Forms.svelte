<script lang="ts">
  import SearchField from '../../../lib/components/SearchField.svelte';
  import Select from '../../../lib/components/Select.svelte';
  import Slider from '../../../lib/components/Slider.svelte';
  import Switch from '../../../lib/components/Switch.svelte';
  import Tabs from '../../../lib/components/Tabs.svelte';
  import TextField from '../../../lib/components/TextField.svelte';

  let enabled = $state(true);
  let progress = $state(96);
  let volume = $state(70);
  let sort = $state('recent');
  let email = $state('');
  let query = $state('');
  const time = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  const sorts = [
    { value: 'recent', label: 'Recently added' },
    { value: 'title', label: 'Title' },
    { value: 'artist', label: 'Artist' },
    { value: 'year', label: 'Year' }
  ];
</script>

<section aria-labelledby="forms">
  <h2 id="forms">Forms</h2>
  <div class="grid">
    <Switch
      bind:checked={enabled}
      label="Download"
      description="Can download the original files."
    />
    <Switch checked label="Administrator" disabled />
    <div>
      <Slider
        bind:value={progress}
        max={252}
        label="Position"
        valueText={(v) => `${time(v)} of ${time(252)}`}
      />
      <p class="num">{time(progress)} / {time(252)}</p>
    </div>
    <Slider bind:value={volume} label="Volume" valueText={(v) => `${v}%`} />
    <Tabs
      label="Audiobooks"
      tabs={[
        { value: 'listening', label: 'Listening' },
        { value: 'finished', label: 'Finished' },
        { value: 'all', label: 'All' }
      ]}
    >
      {#snippet panel(value)}<p>Panel: {value}</p>{/snippet}
    </Tabs>
    <Select items={sorts} bind:value={sort} label="Sort:" />
    <TextField
      label="Email (optional)"
      type="email"
      placeholder="name@example.com"
      bind:value={email}
      hint="Shown on your profile only."
      error={email && !email.includes('@') ? 'Write a valid email address.' : undefined}
    />
    <SearchField
      label="Search the library"
      placeholder="Search albums, artists, tracks"
      shortcut="⌘K"
      bind:value={query}
    />
  </div>
</section>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: var(--space-6) var(--space-10);
    align-items: start;
  }

  p {
    margin: 0;
    color: var(--text-muted);
  }
</style>
