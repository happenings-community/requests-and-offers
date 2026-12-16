import { describe, it, expect } from 'vitest';
import { hashesEqual } from '$lib/utils/hash-label';

const hash = (fill: number) => new Uint8Array(39).fill(fill);

describe('hashesEqual', () => {
  it('is true for two arrays holding the same bytes, and for the same array', () => {
    const a = hash(1);
    expect(hashesEqual(a, hash(1))).toBe(true);
    expect(hashesEqual(a, a)).toBe(true);
  });

  it('is false for different bytes', () => {
    expect(hashesEqual(hash(1), hash(2))).toBe(false);
  });

  it('is false when either side is missing, even when both are', () => {
    expect(hashesEqual(undefined, hash(1))).toBe(false);
    expect(hashesEqual(hash(1), null)).toBe(false);
    expect(hashesEqual(undefined, undefined)).toBe(false);
  });
});
