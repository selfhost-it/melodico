import { describe, expect, it } from 'vitest';
import { orderNote, ruleText } from './labels';

// The messages of the tests are in Italian, the base language.
const names = { genres: new Map([[3, 'Jazz']]), artists: new Map<number, string>() };

describe('ruleText', () => {
  it('reads a rule as the page of a smart playlist shows it', () => {
    expect(ruleText({ field: 'rating', op: 'gte', value: 4 }, names)).toEqual({
      field: 'Voto',
      value: 'almeno 4 stelle'
    });
    expect(ruleText({ field: 'genre', op: 'not', value: 3 }, names).value).toBe('non è Jazz');
    expect(ruleText({ field: 'year', op: 'gte', value: 2020 }, names).value).toBe('dal 2020');
    expect(ruleText({ field: 'plays', op: 'never', value: null }, names).value).toBe(
      'mai ascoltato'
    );
    expect(ruleText({ field: 'favorite', op: 'is', value: true }, names)).toEqual({
      field: 'Preferito',
      value: 'Sì'
    });
  });
});

describe('orderNote', () => {
  it('names the order, and the limit when there is one', () => {
    expect(orderNote('rating')).toBe('Ordinati per voto più alto');
    expect(orderNote('rating', 50)).toBe('Ordinati per voto più alto, solo i primi 50');
  });
});
