<script lang="ts">
  import { formatDuration } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { weekdays, weekLine } from './home';
  let { days, dayIndex }: { days: number[]; dayIndex: number } = $props();
  const id = $props.id();
  const chart = $derived(weekLine(days, dayIndex));
</script>

<div role="img" aria-label={m.home_week_line()}>
  <svg viewBox="-8 0 336 92" aria-hidden="true">
    <defs>
      <linearGradient {id} x1="0" x2="0" y1="0" y2="1">
        <stop stop-color="var(--accent)" stop-opacity=".35" />
        <stop offset="1" stop-color="var(--accent)" stop-opacity="0" />
      </linearGradient>
    </defs>
    <path d={chart.area} fill={'url(#' + id + ')'} />
    <polyline
      points={chart.line}
      stroke="var(--accent)"
      stroke-width="2"
      fill="none"
      stroke-linejoin="round"
    />
    {#each chart.dots as dot, i (i)}
      <circle
        cx={dot.x}
        cy={dot.y}
        r={i === dayIndex ? 5 : 3}
        fill={i === dayIndex ? 'var(--accent)' : 'var(--text)'}
      />
    {/each}
  </svg>
  <div class="days">
    {#each weekdays('narrow') as day, i (i)}
      <span class:current={i === dayIndex}>{day}</span>
    {/each}
  </div>
</div>
<ul class="visually-hidden" aria-label={m.home_week_days()}>
  {#each weekdays('long').slice(0, dayIndex + 1) as day, i (day)}
    <li>{m.home_week_day({ day, time: formatDuration(days[i] / 1000) })}</li>
  {/each}
</ul>

<style>
  svg {
    display: block;
    width: 100%;
  }
  .days {
    display: flex;
    justify-content: space-between;
    padding: 4px calc(2.4% - 4px) 0;
    color: var(--text-muted);
    font-size: 0.625rem;
    font-weight: 500;
  }
  span {
    width: 8px;
    text-align: center;
  }
  .current {
    color: var(--text);
    font-weight: 700;
  }
</style>
