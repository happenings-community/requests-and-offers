import { encodeHashToBase64 } from '@holochain/client';
import type { UIServiceType } from '$lib/types/ui';

/**
 * A to Z as a reader expects it: case and accents ignored, and numbers read as numbers, so
 * "Developer - 2" comes before "Developer - 10". Two equal names fall back to the hash, so
 * the order does not change between loads with the order the network answered in.
 */
export function byName(a: UIServiceType, b: UIServiceType): number {
  return (
    a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true }) ||
    encodeHashToBase64(a.original_action_hash).localeCompare(
      encodeHashToBase64(b.original_action_hash)
    )
  );
}

// Sorting criteria
export type ServiceTypeSortField = 'name' | 'type' | 'created_at' | 'updated_at';
export type ServiceTypeSortDirection = 'asc' | 'desc';

export interface ServiceTypeSortState {
  field: ServiceTypeSortField;
  direction: ServiceTypeSortDirection;
}

export interface ServiceTypeSortReturn {
  sortState: ServiceTypeSortState;
  sortServiceTypes: (serviceTypes: UIServiceType[]) => UIServiceType[];
  updateSort: (field: ServiceTypeSortField, direction?: ServiceTypeSortDirection) => void;
  toggleSort: (field: ServiceTypeSortField) => void;
  getSortIcon: (field: ServiceTypeSortField) => string;
  isSortedBy: (field: ServiceTypeSortField) => boolean;
}

export function useServiceTypeSorting(
  initialField: ServiceTypeSortField = 'name',
  initialDirection: ServiceTypeSortDirection = 'asc'
): ServiceTypeSortReturn {
  // Default: A to Z by name, as the service types lists open (#665)
  const state = $state<ServiceTypeSortState>({
    field: initialField,
    direction: initialDirection
  });

  // Sort service types based on current criteria
  function sortServiceTypes(serviceTypes: UIServiceType[]): UIServiceType[] {
    const sorted = [...serviceTypes].sort((a, b) => {
      let result = 0;

      switch (state.field) {
        case 'name':
          result = byName(a, b);
          break;
        case 'type':
          // Non-technical first (false before true)
          if (a.technical === b.technical) {
            // If same type, sort by name as secondary
            result = byName(a, b);
          } else {
            result = a.technical === b.technical ? 0 : a.technical ? 1 : -1;
          }
          break;
        case 'created_at':
          if (a.created_at && b.created_at) {
            result = new Date(a.created_at).getTime() - new Date(b.created_at).getTime();
          } else if (a.created_at) {
            result = -1;
          } else if (b.created_at) {
            result = 1;
          }
          break;
        case 'updated_at':
          if (a.updated_at && b.updated_at) {
            result = new Date(a.updated_at).getTime() - new Date(b.updated_at).getTime();
          } else if (a.updated_at) {
            result = -1;
          } else if (b.updated_at) {
            result = 1;
          }
          break;
        default:
          result = 0;
      }

      return state.direction === 'desc' ? -result : result;
    });

    return sorted;
  }

  // Update sort criteria
  function updateSort(field: ServiceTypeSortField, direction?: ServiceTypeSortDirection) {
    state.field = field;
    if (direction !== undefined) {
      state.direction = direction;
    }
  }

  // Toggle sort direction for a field
  function toggleSort(field: ServiceTypeSortField) {
    if (state.field === field) {
      // Same field, toggle direction
      state.direction = state.direction === 'asc' ? 'desc' : 'asc';
    } else {
      // Different field, set as new sort field with default direction
      state.field = field;
      state.direction = field === 'type' ? 'asc' : 'desc'; // type defaults to asc (non-technical first), others default to desc
    }
  }

  // Get sort icon for a field
  function getSortIcon(field: ServiceTypeSortField): string {
    if (state.field !== field) {
      return '↕️'; // No sort active for this field
    }
    return state.direction === 'asc' ? '↑' : '↓';
  }

  // Check if currently sorted by a field
  function isSortedBy(field: ServiceTypeSortField): boolean {
    return state.field === field;
  }

  return {
    sortState: state,
    sortServiceTypes,
    updateSort,
    toggleSort,
    getSortIcon,
    isSortedBy
  };
}
