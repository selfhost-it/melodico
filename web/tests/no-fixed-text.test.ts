import { Linter } from 'eslint';
import svelte from 'eslint-plugin-svelte';
import { describe, expect, it } from 'vitest';
import noFixedText from '../lint/no-fixed-text.js';

const config = [
  ...svelte.configs.base,
  {
    files: ['**/*.svelte'],
    plugins: { melodico: { rules: { 'no-fixed-text': noFixedText } } },
    rules: { 'melodico/no-fixed-text': 'error' as const }
  }
];

const fixedTexts = (code: string) =>
  new Linter()
    .verify(code, config, 'Page.svelte')
    .map((problem) => problem.message.replace(/^Fixed text "(.*)": .*$/, '$1'));

describe('no-fixed-text', () => {
  it('reports text and text attributes written in the markup', () => {
    expect(
      fixedTexts('<p>Brani</p><Button label="Altre azioni" /><img alt="Copertina" src="x" />')
    ).toEqual(['Brani', 'Altre azioni', 'Copertina']);
  });

  it('reports the text props of the house components', () => {
    const code = `<Tooltip text="Riproduci" />
      <Dialog title={m.x()} description="Vuoi eliminare la playlist?" />
      <EmptyState description="Nessun album" />
      <TextField error="Scrivi la password." hint="Almeno 8 caratteri" />`;
    expect(fixedTexts(code)).toEqual([
      'Riproduci',
      'Vuoi eliminare la playlist?',
      'Nessun album',
      'Scrivi la password.',
      'Almeno 8 caratteri'
    ]);
  });

  it('reports strings shown by an expression', () => {
    const code = `<p>{'Brani'}</p>
      <p>{count || 'Nessuno'}</p>
      <Button label={playing ? 'Pausa' : 'Riproduci'} />
      <Button aria-label={\`Riproduci \${t.title}\`} />
      <StarRating starLabel={(n) => n + ' stelle'} />`;
    expect(fixedTexts(code)).toEqual([
      'Brani',
      'Nessuno',
      'Pausa',
      'Riproduci',
      'Riproduci …',
      'stelle'
    ]);
  });

  it('passes messages, symbols, styles and other attributes', () => {
    const code = `<h1>melodico</h1>
      <p class="num">{m.tracks_count({ count })} · 42%</p>
      <p>{formatNumber(count, 'en')} {\`\${a} · \${b}\`}</p>
      <Button label={m.more()} type="button" aria-labelledby="{id}-label {id}-value" />
      <Button label={m.play({ kind: 'album' })} class={playing ? 'on' : 'off'} />
      <Icon name={playing ? 'pause' : 'play'} />
      <p>{kind === 'album' && count}</p>
      <img src="x" alt="" onerror={() => (failed = 'yes')} />
      <Dialog closeLabel={m.close()} />
      <style>p { color: red; }</style>`;
    expect(fixedTexts(code)).toEqual([]);
  });
});
