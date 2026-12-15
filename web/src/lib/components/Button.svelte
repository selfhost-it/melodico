<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';

  type Props = HTMLButtonAttributes & {
    variant?: 'primary' | 'secondary' | 'ghost' | 'icon';
    size?: 'md' | 'lg';
    icon?: IconName;
    /** The accessible name of an icon button, which has no text. */
    label?: string;
    children?: Snippet;
  };

  let {
    variant = 'secondary',
    size = 'md',
    icon,
    label,
    children,
    type = 'button',
    class: className,
    ...rest
  }: Props = $props();
</script>

<button
  {type}
  class={['btn', `btn-${variant}`, size === 'lg' && 'btn-lg', className]}
  aria-label={label}
  {...rest}
>
  {#if icon}<Icon name={icon} size={variant === 'icon' ? 20 : 18} />{/if}
  {@render children?.()}
</button>
