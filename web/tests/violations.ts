/** The axe violations that fail a test: those of serious and critical impact. */
export function serious<T extends { impact?: string | null }>(violations: T[]): T[] {
  return violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
}
