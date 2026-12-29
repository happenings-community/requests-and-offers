import { test, expect } from '@playwright/test';
import type { Page } from '@playwright/test';
import { encodeHashToBase64 } from '@holochain/client';
import type { AppWebsocket, Record as HolochainRecord } from '@holochain/client';
import {
  gotoApp,
  selectTimezone,
  createTestClient,
  closeTestClient,
  callZome,
  ensureAcceptedUser,
  ensureServiceType,
  ensureMediumOfExchange,
  decodeRecordEntry
} from '../utils/e2e-helpers.js';

// ============================================================================
// 04 — OFFERS
//
// Full single-agent offer lifecycle through the real UI: create via the
// form, read the detail page, edit, see it in My Listings and the admin
// list, archive it from the My Listings card (Skeleton ConfirmModal), and
// finally delete it.
//
// Detail-page navigation is done by URL (hash resolved via zome call) —
// the list renders both card and table views, so clicking "the" row button
// is ambiguous; the URL is the stable path.
// ============================================================================

const OFFER_TITLE = 'E2E Journey Offer';
const OFFER_TITLE_EDITED = 'E2E Journey Offer (edited)';

async function offerHashByTitle(client: AppWebsocket, title: string): Promise<string> {
  const records = (await callZome(
    client,
    'offers',
    'get_active_offers',
    null
  )) as HolochainRecord[];
  const match = records.find((r) => decodeRecordEntry<{ title: string }>(r)?.title === title);
  if (!match) throw new Error(`[e2e] No active offer titled "${title}"`);
  // Latest records after an edit are Update actions — resolve the original.
  const action = match.signed_action.hashed.content as {
    original_action_address?: Uint8Array;
  };
  return encodeHashToBase64(action.original_action_address ?? match.signed_action.hashed.hash);
}

async function openMyListings(page: Page) {
  await gotoApp(page, '/my-listings');
  await expect(page.getByRole('heading', { name: 'My Listings' })).toBeVisible({
    timeout: 15_000
  });
}

test.describe.serial('04 — offers: full lifecycle through the UI', () => {
  let client: AppWebsocket;

  test.beforeAll(async () => {
    client = await createTestClient();
    await ensureAcceptedUser(client);
    await ensureServiceType(client, 'E2E Service Type');
    await ensureMediumOfExchange(client, 'E2EBASE');
    // A listing names at least one medium (#413); the form's gift choice.
    await ensureMediumOfExchange(client, 'PIF', {
      name: 'Free/Pay it Forward',
      exchange_type: 'base'
    });
  });

  test.afterAll(async () => {
    await closeTestClient(client);
  });

  test('form refuses to save with a link typed but not added', async ({ page }) => {
    const title = 'E2E Unadded Link Offer';
    await gotoApp(page, '/offers/create');

    await page.getByPlaceholder('What are you offering?').fill(title);
    await page
      .getByPlaceholder('Describe your offer in detail (Markdown supported)')
      .fill('Must never be saved: the links chip holds unadded text.');
    await page.getByPlaceholder('Search and select service types...').fill('E2E Service Type');
    await page.locator('label:has-text("E2E Service Type") input[type="checkbox"]').first().check();
    await expect(page.locator('.chip', { hasText: 'E2E Service Type' }).first()).toBeVisible({
      timeout: 5_000
    });
    await selectTimezone(page);
    // A listing names at least one medium of exchange (#413).
    await page
      .locator('label:has-text("Free/Pay it Forward") input[type="checkbox"]')
      .first()
      .check();

    // Type into the links chip and do not press Enter, so the text stays
    // pending in the input rather than becoming a chip.
    await page
      .locator('label:has-text("Links (optional)") input.input-chip-field')
      .fill('https://example.org/unadded');

    await page.getByRole('button', { name: 'Create Offer' }).click();

    await expect(page.locator('aside.alert', { hasText: 'typed but not added' })).toBeVisible();
    await expect(
      page.locator('label:has-text("Links (optional)") input.input-chip-field')
    ).toBeFocused();
    await expect(page).toHaveURL(/\/offers\/create(\?|$)/);

    // The refusal has to reach the DHT: nothing by this title was written.
    const records = (await callZome(
      client,
      'offers',
      'get_active_offers',
      null
    )) as HolochainRecord[];
    expect(records.some((r) => decodeRecordEntry<{ title: string }>(r)?.title === title)).toBe(
      false
    );
  });

  test('the form holds one service type: a second pick replaces the first', async ({ page }) => {
    // A listing names one service type (#256). Ticking a second must not leave
    // two chips behind, because only one would be saved. Nothing is submitted.
    await ensureServiceType(client, 'E2E Second Type');
    await gotoApp(page, '/offers/create');

    const search = page.getByPlaceholder('Search and select service types...');
    await search.fill('E2E Service Type');
    await page.locator('label:has-text("E2E Service Type") input[type="checkbox"]').first().check();
    await expect(page.locator('.chip', { hasText: 'E2E Service Type' }).first()).toBeVisible({
      timeout: 5_000
    });

    await search.fill('E2E Second Type');
    await page.locator('label:has-text("E2E Second Type") input[type="checkbox"]').first().check();
    await expect(page.locator('.chip', { hasText: 'E2E Second Type' }).first()).toBeVisible({
      timeout: 5_000
    });
    await expect(page.locator('.chip', { hasText: 'E2E Service Type' })).toHaveCount(0);
  });

  test('user creates an offer through the form', async ({ page }) => {
    await gotoApp(page, '/offers/create');

    await page.getByPlaceholder('What are you offering?').fill(OFFER_TITLE);
    await page
      .getByPlaceholder('Describe your offer in detail (Markdown supported)')
      .fill('Created by the offers e2e journey.');
    // ServiceTypeSelector renders an UNKEYED {#each} over a list that
    // re-sorts after async loads — clicking a checkbox can race the
    // re-render and toggle a different item. Filter down to a single option
    // first, then verify the selection chip shows the intended name.
    await page.getByPlaceholder('Search and select service types...').fill('E2E Service Type');
    await page.locator('label:has-text("E2E Service Type") input[type="checkbox"]').first().check();
    await expect(page.locator('.chip', { hasText: 'E2E Service Type' }).first()).toBeVisible({
      timeout: 5_000
    });
    // Time zone is required and has no default — without it the submit stays disabled.
    await selectTimezone(page);
    // A listing names at least one medium of exchange (#413).
    await page
      .locator('label:has-text("Free/Pay it Forward") input[type="checkbox"]')
      .first()
      .check();

    await page.getByRole('button', { name: 'Create Offer' }).click();

    await expect(page).toHaveURL(/\/offers$/, { timeout: 15_000 });
    // Title renders in both card and table views — scope to the first match.
    await expect(page.locator(`text=${OFFER_TITLE}`).first()).toBeVisible({ timeout: 10_000 });
  });

  test('offer detail page renders the offer', async ({ page }) => {
    const hash = await offerHashByTitle(client, OFFER_TITLE);
    await gotoApp(page, `/offers/${hash}`);

    await expect(page.getByRole('heading', { name: OFFER_TITLE }).first()).toBeVisible({
      timeout: 15_000
    });
    await expect(page.locator('text=Created by the offers e2e journey.').first()).toBeVisible();
    // Use the heading role — a plain text match hits the hidden nav
    // dropdown's "Service Types" item first.
    await expect(page.getByRole('heading', { name: 'Service Type', exact: true })).toBeVisible();
    await expect(page.locator('text=E2E Service Type').first()).toBeVisible();
  });

  test('the service type page lists the offer', async ({ page }) => {
    // The page filters listings by the one hash each names. A filter that
    // treats the hash as a list walks its bytes and never matches (#256).
    const serviceTypeHash = encodeHashToBase64(await ensureServiceType(client, 'E2E Service Type'));
    await gotoApp(page, `/service-types/${serviceTypeHash}`);

    await expect(page.getByRole('heading', { name: 'E2E Service Type' }).first()).toBeVisible({
      timeout: 15_000
    });
    await expect(page.locator(`text=${OFFER_TITLE}`).first()).toBeVisible({ timeout: 15_000 });
  });

  test('user edits the offer through the form', async ({ page }) => {
    const hash = await offerHashByTitle(client, OFFER_TITLE);
    await gotoApp(page, `/offers/${hash}/edit`);

    const titleInput = page.getByPlaceholder('What are you offering?');
    await expect(titleInput).toHaveValue(OFFER_TITLE, { timeout: 15_000 });

    await titleInput.fill(OFFER_TITLE_EDITED);
    await page.getByRole('button', { name: 'Update Offer' }).click();

    // On success the edit page navigates to the detail page — wait for that
    // instead of reloading, which would abort the in-flight zome call.
    await expect(page).toHaveURL(/\/offers\/[^/?]+(\?|$)/, { timeout: 20_000 });
    await expect(page.getByRole('heading', { name: OFFER_TITLE_EDITED }).first()).toBeVisible({
      timeout: 15_000
    });

    // The edit form is behind the listing now. Back goes to the offers list, not
    // back into the form (#349 review).
    await page.getByTestId('back-button').click();
    await expect(page).toHaveURL(/\/offers\/?(\?|$)/, { timeout: 15_000 });
  });

  // KNOWN APP GAP: list surfaces (my-listings, /offers, /admin/offers) render
  // the ORIGINAL record, so they keep the pre-edit title; only the detail
  // page resolves the latest record. The list assertions below use the
  // original title deliberately — tighten them when lists resolve updates.
  test('my listings shows the active offer', async ({ page }) => {
    await openMyListings(page);

    await page.getByRole('button', { name: /Active offers/ }).click();
    await expect(page.locator(`text=${OFFER_TITLE}`).first()).toBeVisible({
      timeout: 15_000
    });
  });

  test('admin offers page lists the offer', async ({ page }) => {
    await gotoApp(page, '/admin/offers');

    await expect(page.getByRole('heading', { name: 'Offers Management' })).toBeVisible({
      timeout: 30_000
    });
    await expect(page.locator(`text=${OFFER_TITLE}`).first()).toBeVisible({
      timeout: 15_000
    });
  });

  test('user archives the offer from my listings', async ({ page }) => {
    await openMyListings(page);
    await page.getByRole('button', { name: /Active offers/ }).click();
    await expect(page.locator(`text=${OFFER_TITLE}`).first()).toBeVisible({
      timeout: 15_000
    });

    // The card's Archive button; the Archived view is a tab, not a button.
    await page.getByRole('button', { name: 'Archive', exact: true }).first().click();
    // Card archive uses a Skeleton ConfirmModal (not a native dialog).
    await expect(
      page.locator('text=Are you sure you want to archive this offer?').first()
    ).toBeVisible({ timeout: 10_000 });
    // The modal's confirm button comes after the card's in the DOM.
    await page.getByRole('button', { name: 'Archive', exact: true }).last().click();

    // The offer leaves Active offers and shows under Archived.
    await page.getByRole('button', { name: /Archived/ }).click();
    await expect(page.locator(`text=${OFFER_TITLE}`).first()).toBeVisible({
      timeout: 15_000
    });

    // Anti-criterion: archived offers leave the public active list.
    await gotoApp(page, '/offers');
    await expect(page.locator(`text=${OFFER_TITLE}`)).toBeHidden({ timeout: 15_000 });
  });

  test('user removes the archived offer', async ({ page }) => {
    // A listing is removed, never deleted (#234): it is kept, with who removed it and
    // why, and moves from Archived to Removed.
    await openMyListings(page);
    await page.getByRole('button', { name: /Archived/ }).click();
    await expect(page.locator(`text=${OFFER_TITLE}`).first()).toBeVisible({
      timeout: 15_000
    });

    await page.getByRole('button', { name: 'Remove', exact: true }).first().click();
    await expect(page.locator('text=Remove this offer?').first()).toBeVisible({ timeout: 10_000 });
    // The reason is optional for your own listing; given here, it is kept and shown.
    await page.getByLabel('Reason (optional)').fill('No longer offered');
    await page.getByRole('button', { name: 'Submit', exact: true }).click();

    await expect(page.locator(`text=${OFFER_TITLE}`)).toBeHidden({ timeout: 15_000 });
    await page.getByRole('button', { name: /Removed/ }).click();
    await expect(page.locator(`text=${OFFER_TITLE}`).first()).toBeVisible({ timeout: 15_000 });
    await expect(page.getByTestId('removed-badge').first()).toBeVisible();
    await expect(page.getByText('Reason: No longer offered').first()).toBeVisible();
  });
});
