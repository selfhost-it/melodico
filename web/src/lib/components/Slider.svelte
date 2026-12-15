<script lang="ts">
  import { Slider } from 'bits-ui';

  /** Progress or volume: arrows step, Home/End go to the ends (bits-ui has no Page Up/Down). */
  let {
    value = $bindable(0),
    min = 0,
    max = 100,
    step = 1,
    label,
    valueText,
    onchange
  }: {
    value?: number;
    min?: number;
    max?: number;
    step?: number;
    /** The accessible name, such as "Volume". */
    label: string;
    /** What a screen reader says for a value, such as "1:36 di 4:12". */
    valueText?: (value: number) => string;
    /** Called when the user lets go, not on every step of a drag. */
    onchange?: (value: number) => void;
  } = $props();
</script>

<Slider.Root type="single" bind:value {min} {max} {step} onValueCommit={onchange} class="slider">
  <span class="slider-track"><Slider.Range class="slider-range" /></span>
  <Slider.Thumb
    index={0}
    class="slider-thumb"
    aria-label={label}
    aria-valuetext={valueText?.(value)}
  />
</Slider.Root>
