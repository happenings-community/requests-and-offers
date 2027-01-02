import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { Effect as E } from 'effect';
import { ZOME_READ_CONCURRENCY } from '$lib/utils/effect';

/**
 * Anita's design review of the organizations pages (December 2026): the list says who
 * coordinates each organization, and the create form says what happens after submitting.
 */

const reads = vi.hoisted(() => ({
  asked: [] as string[],
  failOnce: new Set<number>(),
  hold: false
}));
const hash = (fill: number) => new Uint8Array(39).fill(fill);

vi.mock('$lib/stores/users.store.svelte', () => ({
  default: {
    getUserByActionHash: (h: Uint8Array) => {
      reads.asked.push(String(h[0]));
      if (reads.hold) return E.never;
      if (reads.failOnce.delete(h[0])) return E.fail(new Error('no answer yet'));
      if (h[0] === 1) return E.succeed({ name: 'Amara Okonkwo' });
      if (h[0] === 2) return E.succeed({ name: 'Priya Raman' });
      if (h[0] === 3) return E.succeed({ name: 'Nadia .' });
      return E.succeed(null);
    }
  }
}));
vi.mock('@skeletonlabs/skeleton', async () => ({
  Avatar: (await import('../../mocks/Empty.svelte')).default,
  getModalStore: () => ({ trigger: vi.fn() })
}));
vi.mock('$app/stores', () => ({
  page: {
    subscribe: (run: (v: unknown) => void) => (
      run({ url: new URL('http://x/organizations') }),
      () => undefined
    )
  }
}));

const { default: Host } = await import('../../mocks/CoordinatorNamesHost.svelte');
const { default: OrganizationsTable } = await import(
  '$lib/components/organizations/OrganizationsTable.svelte'
);

const org = (name: string, coordinators: Uint8Array[]) =>
  ({ name, description: '', members: [], coordinators, original_action_hash: hash(90) }) as never;

const settle = async () => {
  flushSync();
  await tick();
  await new Promise((r) => setTimeout(r, 0));
  flushSync();
};

beforeEach(() => {
  cleanup();
  reads.asked.length = 0;
  reads.failOnce.clear();
  reads.hold = false;
});

describe('useCoordinatorNames', () => {
  it("names each organization's coordinators, and reads each coordinator once", async () => {
    render(Host, {
      props: {
        organizations: [
          org('Open Tech Coop', [hash(1), hash(2)]),
          org('hAppenings CIC', [hash(1)])
        ],
        onNames: () => undefined
      }
    });
    await settle();
    expect(screen.getAllByTestId('names').map((p) => p.textContent)).toEqual([
      'Amara Okonkwo, Priya Raman',
      'Amara Okonkwo'
    ]);
    // Amara coordinates both, and is read once.
    expect(reads.asked.sort()).toEqual(['1', '2']);
  });

  it('reads no more coordinators at once than the bound (#635)', async () => {
    const many = Array.from({ length: ZOME_READ_CONCURRENCY + 4 }, (_, i) => hash(10 + i));
    reads.hold = true;
    render(Host, { props: { organizations: [org('Big Co', many)], onNames: () => undefined } });
    await settle();

    expect(reads.asked).toHaveLength(ZOME_READ_CONCURRENCY);
  });

  it('leaves out a coordinator whose profile cannot be read, and shows a single name without its dot', async () => {
    render(Host, {
      props: { organizations: [org('Solo Co', [hash(9), hash(3)])], onNames: () => undefined }
    });
    await settle();
    expect(screen.getByTestId('names').textContent).toBe('Nadia');
  });

  it('asks again for a coordinator whose read failed, the next time the list changes', async () => {
    reads.failOnce.add(2);
    const errors = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const view = render(Host, {
      props: { organizations: [org('Open Tech Coop', [hash(2)])], onNames: () => undefined }
    });
    await settle();
    expect(screen.getByTestId('names').textContent).toBe('');

    await view.rerender({
      organizations: [org('Open Tech Coop', [hash(2)]), org('hAppenings CIC', [hash(1)])],
      onNames: () => undefined
    });
    await settle();
    expect(screen.getAllByTestId('names')[0].textContent).toBe('Priya Raman');
    expect(reads.asked.filter((n) => n === '2')).toHaveLength(2);
    errors.mockRestore();
  });
});

describe('the organizations table', () => {
  it('says who coordinates each organization when given their names', () => {
    render(OrganizationsTable, {
      props: {
        organizations: [org('Open Tech Coop', [hash(1)])],
        coordinatorsOf: () => ['Amara Okonkwo', 'Priya Raman']
      }
    });
    const lines = screen.getAllByTestId('coordinated-by').map((d) => d.textContent?.trim());
    // Once in the desktop table and once in the mobile cards.
    expect(lines).toEqual([
      'Coordinated by Amara Okonkwo, Priya Raman',
      'Coordinated by Amara Okonkwo, Priya Raman'
    ]);
  });

  it('says nothing about coordinators without names, as on the admin page', () => {
    render(OrganizationsTable, { props: { organizations: [org('Open Tech Coop', [hash(1)])] } });
    expect(screen.queryAllByTestId('coordinated-by')).toHaveLength(0);
  });
});

describe('the organization form', () => {
  const source = readFileSync(
    resolve(process.cwd(), 'src/lib/components/organizations/OrganizationForm.svelte'),
    'utf8'
  );
  const markup = source.slice(source.indexOf('</script>'));

  it('says, when creating, that administrators review a new organization first', () => {
    const note = markup.indexOf('data-testid="organization-review-note"');
    expect(note).toBeGreaterThan(-1);
    // Only when creating: the note sits inside the create-mode guard, before the submit button.
    expect(markup.lastIndexOf("{#if mode === 'create'}", note)).toBeGreaterThan(-1);
    expect(markup.indexOf('type="submit"')).toBeGreaterThan(note);
    // The words as a member reads them, whatever line breaks the formatter puts in.
    const words = markup.slice(note, note + 400).replace(/\s+/g, ' ');
    expect(words).toContain(
      'Administrators review each new organization before it appears in the Organizations list. Until then, its page shows it as pending.'
    );
  });

  it('promises no timing, notification or verification the app does not have', () => {
    const note = markup.indexOf('data-testid="organization-review-note"');
    expect(markup.slice(note, note + 400)).not.toMatch(/business days|notify|verified by/i);
  });
});
