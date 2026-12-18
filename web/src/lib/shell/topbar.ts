import { getContext, setContext } from 'svelte';

// The shell measures the top bar once for page headings and virtual lists.
const KEY = Symbol('top bar height');

export const setTopBarHeight = (height: () => number) => setContext(KEY, height);
export const getTopBarHeight = () => getContext<(() => number) | undefined>(KEY);
