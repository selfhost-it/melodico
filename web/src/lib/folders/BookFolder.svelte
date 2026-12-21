<script lang="ts">
  import FolderTable from './FolderTable.svelte';
  import type { BookEntry } from './folders';

  let { names, entries }: { names: string[]; entries: BookEntry[] } = $props();
</script>

<FolderTable root="audiobooks" {names} {entries} />
