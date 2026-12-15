import { describe, expect, it } from 'vitest';
import { looksLikeEmail, requirements, type NewAdmin } from './requirements';

const good: NewAdmin = {
  username: 'giulia',
  email: '',
  password: 'notte-di-vinile',
  confirm: 'notte-di-vinile'
};

const unmet = (admin: Partial<NewAdmin>) =>
  requirements({ ...good, ...admin })
    .filter((r) => !r.met)
    .map((r) => r.key);

describe('requirements', () => {
  it('are met by a username, a long password twice and no email', () => {
    expect(unmet({})).toEqual([]);
  });

  it('want a username that is not only spaces', () => {
    expect(unmet({ username: '  ' })).toEqual(['username']);
    expect(unmet({ username: 'g' })).toEqual([]);
  });

  it('take an email only if it looks like one', () => {
    expect(unmet({ email: ' giulia@casa.lan ' })).toEqual([]);
    expect(unmet({ email: 'giulia' })).toEqual(['email']);
  });

  it('want a password of 10 to 128 characters that is not the username', () => {
    const short = 'nove-nove';
    expect(unmet({ password: short, confirm: short })).toEqual(['password']);
    const long = 'x'.repeat(129);
    expect(unmet({ password: long, confirm: long })).toEqual(['password']);
    expect(unmet({ password: 'x'.repeat(128), confirm: 'x'.repeat(128) })).toEqual([]);
    // Characters, not bytes: ten accented letters are enough.
    expect(unmet({ password: 'è'.repeat(10), confirm: 'è'.repeat(10) })).toEqual([]);
    const same = { username: 'GiuliaRossi', password: 'giuliarossi', confirm: 'giuliarossi' };
    expect(unmet(same)).toEqual(['password']);
  });

  it('want the same password twice', () => {
    expect(unmet({ confirm: 'notte-di-vinilE' })).toEqual(['match']);
    expect(unmet({ password: '', confirm: '' })).toEqual(['password', 'match']);
  });
});

describe('looksLikeEmail', () => {
  it('wants one @ between a local part and a domain, without spaces', () => {
    expect(looksLikeEmail('a@b')).toBe(true);
    for (const email of ['@b', 'a@', 'a@b@c', 'a b@c', 'ab'])
      expect(looksLikeEmail(email)).toBe(false);
    expect(looksLikeEmail(`${'a'.repeat(250)}@b.it`)).toBe(false);
  });
});
