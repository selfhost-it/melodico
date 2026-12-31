<script lang="ts">
  import { m } from '../paraglide/messages';
  import { formatClock, formatNumber } from '../i18n/format';
  import { json, type Report } from './report';

  let { result }: { result: Report } = $props();
  const totals = $derived([result.music, result.audiobook, result.radio]);
</script>

<p>
  {m.diagnostics_summary({
    duration: formatClock(result.duration_seconds),
    starts: formatNumber(totals.reduce((sum, item) => sum + item.start_attempts, 0)),
    stalls: formatNumber(totals.reduce((sum, item) => sum + item.rebuffer_events, 0)),
    errors: formatNumber(totals.reduce((sum, item) => sum + item.fatal_errors, 0))
  })}
</p>
<p>{m.diagnostics_limit()}</p>
<!-- The technical report can be long. Let keyboard users scroll it. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<pre
  role="region"
  aria-label={m.diagnostics_json()}
  tabindex="0"
  data-testid="playback-report">{json(result)}</pre>

<style>
  p,
  pre {
    margin: 0;
  }
  pre {
    flex: none;
    padding: var(--space-3);
    background: var(--white-06);
    border-radius: var(--radius-lg);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: var(--font-size-sm);
  }
</style>
