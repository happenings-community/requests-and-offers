import { encodeHashToBase64, type ActionHash } from '@holochain/client';

type Named = { readonly name: string; readonly original_action_hash?: ActionHash };

const hashText = (entity: Named): string =>
  entity.original_action_hash ? encodeHashToBase64(entity.original_action_hash) : '';

/**
 * A to Z as a reader expects it: case and accents ignored, and numbers read as numbers, so
 * "Developer - 2" comes before "Developer - 10". Two equal names fall back to the hash, so
 * the order does not change between loads with the order the network answered in.
 */
export function byName(a: Named, b: Named): number {
  return (
    a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true }) ||
    hashText(a).localeCompare(hashText(b))
  );
}
