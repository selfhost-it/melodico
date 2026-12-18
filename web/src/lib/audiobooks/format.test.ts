import { expect, it } from 'vitest';
import { countdown, remaining } from './format';

it('converts only the remaining listening time and labels non-default rates', () => {
  const hour = 3_600_000;
  expect(remaining(hour, 1, 'it')).toBe('mancano 1 h');
  expect(remaining(hour, 1.5, 'it')).toBe('mancano 40 min a 1,5×');
  expect(remaining(hour, 0.75, 'en')).toBe('1 hr 20 min left at 0.75×');
});

it('rounds the chapter countdown up after applying the rate and stops at zero', () => {
  expect(countdown(150001, 2.5, 'it')).toBe('−1:01 a 2,5×');
  expect(countdown(1, 1.25, 'en')).toBe('−0:01 at 1.25×');
  expect(countdown(-10, 1)).toBe('−0:00');
});
