# UI Structure Documentation

This document provides a comprehensive overview of the UI structure for the Requests and Offers application.

## Project Structure

The UI is built with:

- SvelteKit as the framework
- TailwindCSS for styling
- SkeletonUI for UI components
- Svelte 5 features (runes and native HTML events)
- **Effect TS (effect)** for functional error handling and asynchronous operations

## Overview of UI Architecture

The UI follows a structured architecture with clear separation of concerns:

1. **Components Layer** - Reusable UI elements and views
2. **Composables Layer** - Component logic abstraction
3. **Stores Layer** - State management with Effect integration
4. **Services Layer** - Backend communication with Holochain
5. **Schema/Types Layer** - Type definitions and validations
6. **Error Handling Layer** - Centralized error management

This multi-layered approach promotes maintainability, testability, and clean code practices throughout the application.

Main directories under `ui/src`:

- `routes`: pages
- `lib/components`: components, by domain, plus `shared`
- `lib/composables`: component logic
- `lib/stores`: Svelte 5 stores
- `lib/services`: Effect-TS services that call the zomes
- `lib/schemas`, `lib/errors`, `lib/types`, `lib/utils`

## Routes

SvelteKit file-based routing, in `ui/src/routes`.
`/` is the home page; the other member pages are in the `(public)` group and the admin pages in `admin`.

| Area | Member routes |
|---|---|
| Requests | `/requests`, `/requests/create`, `/requests/[id]`, `/requests/[id]/edit` |
| Offers | `/offers`, `/offers/create`, `/offers/[id]`, `/offers/[id]/edit` |
| My Listings | `/my-listings` |
| Exchanges | `/exchanges`, `/exchanges/propose`, `/exchanges/[id]`, `/exchanges/[id]/counter` |
| Messages | `/messages`, `/messages/[user]`, `/messages/blocked` |
| Organizations | `/organizations`, `/organizations/create`, `/organizations/[id]`, `/organizations/[id]/edit` |
| Service types | `/service-types`, `/service-types/suggest`, `/service-types/[id]` |
| Profiles | `/user`, `/user/create`, `/user/edit`, `/users`, `/users/[id]` |
| Other | `/tags/[tag]` (redirects to `/service-types`: tags were removed), `/test-status-history` |

Admin routes, under `/admin`: `administrators`, `users` (and `users/status-history`), `organizations` (and `organizations/status-history`), `requests`, `offers`, `service-types` (`create`, `moderate`, `[id]`, `[id]/edit`), `mediums-of-exchange` (`create`, `[id]/edit`), `hrea` and `hrea-test`.

### Page Widths

Member pages use two content widths, both defined in `ui/tailwind.config.ts`. Most pages use one of them; a few forms and profile pages still size their own column (user create and edit, organisation create, the organisation page), centred by the root layout:

- **Page width**: `container mx-auto`. The container stops at 1280px and is centred, so listings and tables do not stretch across a wide screen. Below 1280px it follows Tailwind's own steps.
- **Reading column**: `container mx-auto max-w-reading` (48rem, 768px), for a page read top to bottom: an exchange, a proposal or counter proposal, a conversation, an edit form.

A page or component does not set a column width of its own beside `container` (`max-w-2xl`, `lg:max-w-4xl`, `max-w-prose`, `max-w-[60rem]`, ...); `tests/unit/theme/page-width.test.ts` reads the class attributes in `src/routes` and `src/lib` (quoted, or in braces with no braces inside) and fails when one does. The home page keeps its own landing layout.

Service type and medium tags (`ServiceTypeTag`, `MediumOfExchangeTag`) stay on one line wherever they are drawn (tables, cards, modals, detail pages) and cut a long name with an ellipsis; the full name stays in the markup and in the chip's `title`, and an error chip's `title` carries the whole error. Electron on macOS does not show `title` reliably, so when a name (or an error) is actually cut the chip draws it in full above itself on hover, and on keyboard focus where the tag is a link (`ChipTip`, measured by `isCut` in `utils/truncation.ts`). The chip keeps its `title`, which also carries a service type's description, so where `title` does show, both can appear. On a touch screen a tap stands in for hover in a mobile browser; the desktop app has no touch case. Every other chip still wraps between words (`app.postcss`).

## Services, Stores and Composables

- Services: [Frontend Services API](api/frontend/services.md) and [Services Layer](services-layer.md).
- Stores: [Frontend Stores API](api/frontend/stores.md) and [State Management](state-management.md).
- Composables: [Frontend Composables API](api/frontend/composables.md).

## Components

Components are organised by domain under `ui/src/lib/components`, and take their logic from composables and stores.
They are described in the [Component Library](component-library.md).

## Errors and Schemas

Each domain has its tagged errors and its schemas: see [errors](api/frontend/errors.md) and [schemas](api/frontend/schemas.md).

## Testing

- `tests/sweettest`: backend tests.
- `ui/tests/unit`: Vitest tests of services, stores, composables and components.
- `ui/tests/integration`: front-end tests across layers.
- `ui/tests/e2e`: Playwright journeys against a sandbox conductor.
