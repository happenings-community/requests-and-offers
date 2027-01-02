import type { CacheableEntity } from './index';

/**
 * Puts a re-read entity where it already stands in a list. False when the list does not hold it.
 *
 * `syncCacheToState(entity, 'add')` moves an entity to the end. With several reads in flight
 * they finish in any order (#635), so a re-read of the whole list would shuffle it.
 */
export const replaceInPlace = <T extends CacheableEntity>(list: T[], entity: T): boolean => {
  const hash = entity.original_action_hash?.toString();
  const index = list.findIndex((item) => item.original_action_hash?.toString() === hash);
  if (!hash || index === -1) return false;
  list[index] = entity;
  return true;
};
