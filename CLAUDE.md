# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Skills Usage (Important)

Before exploring the codebase for implementation tasks, **always check if a skill matches the task** and invoke it first using the Skill tool:

- **Stores, services, or domain layers** → invoke `effect-ts-7layer-architecture`
- **hREA, proposals, intents, or GraphQL** → invoke `hrea-integration`
- **Dogfood builds on a throwaway network, the dogfood pre-release, the joiner check** → invoke `dogfood-network`

Skills contain verified patterns from this codebase. Load them BEFORE launching explore agents or reading reference files manually.

## Development Commands

```bash
# Environment
nix develop                    # Required for zomes - enters Nix shell (Holochain 0.7)
bun install                    # Install dependencies

# Dev servers
bun start                      # Development mode (2 agents), plus the conductor inspector page (INSPECTOR_PORT, WEB_OPEN=0)
AGENTS=3 bun start             # Custom number of agents
bun start:web                  # Browser tabs, one URL per member, Vite HMR, plus a conductor inspector page (AGENTS=n, WEB_OPEN=0); see documentation/guides/web-dev-mode.md

# Building
bun build:zomes                # Build Rust zomes (requires Nix)
bun build:happ                 # Build complete hApp

# Testing
bun test                       # All tests (builds zomes + runs integration tests)
cd ui && bun run test:unit     # Unit tests (no Nix needed)
cd ui && bun vitest run tests/unit/path/to/file.test.ts  # Single test file
cd ui && bun test:e2e          # E2E suite (Playwright + live sandbox conductor; needs bun build:happ first)
cd ui && bunx playwright test tests/e2e/specs/04-offers.spec.ts  # Single e2e spec (standalone-runnable)

# Code quality (from ui/ directory)
cd ui && bun run lint && bun run format && bun run check
```

**Holochain 0.7 notes**: HDK 0.7.0, HDI 0.8.0, holonix `main-0.7`. An `Action` is a header plus an `ActionData` enum: match `action.data` (`ActionData::Create`, `::Update`, ...) and read `action.author()`. In `validate`, `FlatOp::CreateEntry` / `CreateRecord` / `Update` / `Delete` / `Link(OpLink::..)` / `AgentActivity` replace the 0.6 `Store*` and `Register*` variants, and `EntryCreationAction` is `TypedAction<EntryCreationData>`. 0.7 changes every DNA hash and cannot read 0.6 databases. Still true from 0.6: `LinkQuery::new()` + `GetStrategy::Local`, `delete_link()` requires `GetOptions::default()`, DNA manifest uses `path`. On the client side, `@holochain/client` 0.21 mirrors the split: read `record.signed_action.hashed.content.header.author` / `.timestamp` and `content.data.type`, and `dumpNetworkStats()` nests connections under `transport_stats`.

## Continuous Integration

Pull requests to `dev` and `main` run type check, the front-end unit suite, a lint report, the zome crates' own unit tests (`Zomes (unit tests)`, `cargo test --lib`) and a zome build that packs the hApp.
Sweettest and e2e are not on that path: label a pull request `run:sweettest`, `run:e2e` or `run:heavy` to run them against it, or dispatch **Heavy tests (manual)** from the Actions tab against a branch or tag.
A separate check warns when a pull request changes a zome without the matching label: `zome:integrity` and `breaking-change` for an integrity zome, `zome:coordinator` for a coordinator zome.
Full detail: `documentation/guides/continuous-integration.md`.

Three rules worth holding when touching the pipeline. Change any `package.json` and you must run `bun install` and commit `bun.lock` in the same commit, because CI installs with `--frozen-lockfile`. And `.github` is no longer blanket-ignored, but two paths in it still are (the issue and pull-request templates), each commented in `.gitignore`. And lint any workflow change before committing: `actionlint`, or at least `bash -n` over each `run:` block. A comment inside a single-quoted `bash -c '...'` script is still code, and an apostrophe in it closes the quote, which has broken every Sweettest leg before now. `actionlint` reports one known false positive (SC2016 on the sampler's `trap`), so read its findings rather than its exit code.

## Architecture Overview

**Holochain hApp** with **SvelteKit frontend** using a **7-layer Effect-TS architecture**. Peer-to-peer mutual aid app for requests and offers.
R&O is a mutual aid app, and the term "bulletin board" is retired (Soushi, 25 November 2026): do not use it in code, docs, commits or PRs.

### 7-Layer Pattern
1. **Service** - Effect-native services with `Context.Tag` dependency injection
2. **Store** - Svelte 5 Runes with Effect integration and standardized helpers
3. **Schema** - `Schema.Class` validation at business boundaries
4. **Errors** - `Data.TaggedError` domain-specific errors
5. **Composables** - Component logic abstraction bridging stores and components
6. **Components** - Svelte 5 with accessibility focus
7. **Testing** - Sweettest (backend) + Vitest (frontend) + Playwright e2e (full stack)

### Tech Stack
- **Backend**: Holochain (Rust) + hREA framework
- **Frontend**: SvelteKit 5 + Svelte 5 Runes + Effect-TS + TypeScript
- **Styling**: TailwindCSS + Skeleton UI
- **Testing**: Sweettest + Vitest
- **Package Manager**: Bun (Nix required for zome compilation)

### Project Structure
```
requests-and-offers/
├── dnas/requests_and_offers/     # Holochain DNA (coordinator & integrity zomes)
├── ui/                           # SvelteKit frontend
│   ├── src/lib/
│   │   ├── services/             # Effect-TS services (one per domain)
│   │   ├── stores/               # Svelte stores with Effect integration
│   │   ├── composables/          # Business logic abstraction
│   │   ├── schemas/              # Effect Schema validation
│   │   ├── errors/               # Tagged error definitions
│   │   └── utils/store-helpers/  # Shared store utility functions
│   ├── src/routes/               # SvelteKit pages
│   └── tests/e2e/                # Playwright e2e suite (ordered journey specs + conductor setup)
├── tests/sweettest/              # Sweettest integration tests (Rust)
└── documentation/                # Project docs
```

## Key Patterns

### Service Pattern (`Context.Tag` class)
Template: `ui/src/lib/services/zomes/serviceTypes.service.ts`
```typescript
export interface MyService {
  readonly myMethod: (input: MyInput) => E.Effect<Output, MyError>;
}

export class MyServiceTag extends Context.Tag('MyService')<MyServiceTag, MyService>() {}

export const MyServiceLive = Layer.effect(
  MyServiceTag,
  E.gen(function* () {
    const holochainClient = yield* HolochainClientServiceTag;

    const wrapZomeCall = <T>(zomeName: string, fnName: string, payload: unknown, context: string) =>
      wrapZomeCallWithErrorFactory(holochainClient, zomeName, fnName, payload, context, MyError.fromError);

    const myMethod = (input: MyInput) => wrapZomeCall('my_zome', 'my_fn', input, 'context');

    return MyServiceTag.of({ myMethod });
  })
);
```

### `wrapZomeCallWithErrorFactory` (from `utils/zome-helpers.ts`)
The standard way to convert Holochain's Promise-based `callZome()` into Effect-based calls. Uses `E.tryPromise` internally — calls `waitForConnection()` then `callZome()`, wrapping errors via the factory function.

### Error Pattern (`Data.TaggedError`)
Template: `ui/src/lib/errors/service-types.errors.ts`
```typescript
export class MyError extends Data.TaggedError('MyError')<{
  readonly message: string;
  readonly cause?: unknown;
  readonly context?: string;
}> {
  static fromError(error: unknown, context: string): MyError {
    const message = error instanceof Error ? error.message : String(error);
    return new MyError({ message: `${context}: ${message}`, cause: error, context });
  }
}
```

### Schema Pattern (`Schema.Class`)
Template: `ui/src/lib/schemas/service-types.schemas.ts`
```typescript
export class MyInput extends Schema.Class<MyInput>('MyInput')({
  name: Schema.String.pipe(Schema.minLength(2), Schema.maxLength(100)),
  description: Schema.String.pipe(Schema.minLength(10)),
}) {}
```

### Store Helper Functions (`utils/store-helpers/`)
Key helpers used across all stores:
- **Core**: `withLoadingState`, `createErrorHandler`, `createLoadingStateSetter`
- **Cache**: `createGenericCacheSyncHelper`, `createCacheLookupFunction`, `createStatusTransitionHelper`, `processMultipleRecordCollections`
- **Records**: `createUIEntityFromRecord`, `mapRecordsToUIEntities`, `createEntityCreationHelper`
- **Events**: `createStatusAwareEventEmitters`
- **Fetching**: `createEntityFetcher`

### Zome errors (`utils/src/errors.rs`)

**Rule for every zome function, human or agent written:** a zome returns errors from `dnas/requests_and_offers/utils/src/errors.rs`, never a message built by hand with `wasm_error!(WasmErrorInner::Guest(...))`.
`CommonError` covers the generic cases (`EntryNotFound`, `RecordNotFound`, `LinkNotFound`, `EntryOperationFailed`, `InvalidData`, ...), and each domain has its own `thiserror` enum (`UsersError`, `OrganizationsError`, `AdministrationError`, `StatusError`, `ServiceTypeError`, `MessagingError`), each with an `impl From<...> for WasmError`, so `?` converts it.
A domain without an enum gets one there, with its `From` impl, in the PR that needs it.
```rust
use utils::errors::CommonError;

let record = get(hash.clone(), GetOptions::default())?
  .ok_or(CommonError::RecordNotFound("the just created request".to_string()))?;
```
Older code on dev still builds errors by hand in places; it migrates when it is touched, and a review flags any new one.

**The same rule holds for validation.** Every `ValidateCallbackResult::Invalid` reason in an integrity zome comes from a per-domain validation enum in `utils/src/errors.rs` (`CommonValidationError`, `UserValidationError`, `OrganizationValidationError`, `StatusValidationError`, `ServiceTypeValidationError`, `MediumOfExchangeValidationError`, `RequestValidationError`, `OfferValidationError`, `ExchangeValidationError`, `MessagingValidationError`, `TimeframeValidationError` and `ListingValidationError` for a listing's timeframe and figures, and `GrantValidationError` for the chain of grants, which the shared checks in `utils/src/grants.rs` return too), through the shared helper `invalid`, never a string written at the call site. `invalid` takes only a `ValidationReason`, a sealed trait those enums implement, so a string does not compile there. The validation enums have no `From<...> for WasmError`: a refusal is a verdict, not an error. A rule written as a pure function returning `ValidateCallbackResult`, as messaging's are, uses `verdict`, which is `invalid` without the `Ok`.
A variant's `#[error]` text is what peers, tests and the UI read, so changing it changes the network's verdicts; `validation_reason_tests` pins every one.
A new rule adds its variant, and its text to that test, in the PR that needs it.
```rust
use utils::errors::{invalid, OfferValidationError};

if offer.title.is_empty() {
  return invalid(OfferValidationError::TitleEmpty);
}
```
The sealed trait guards only `invalid` and `verdict`: a refusal written as `ValidateCallbackResult::Invalid(..)` by hand still compiles, and review flags it.

## Domains

All 9 domains follow the 7-layer pattern. Use **Service Types** as the reference template:
- Service Types, Requests, Offers, Users, Organizations, Administration, Exchanges, Mediums of Exchange, Messaging

## Testing Gotchas

- **Effect-TS inline deps**: Vitest config requires `server.deps.inline: [/@effect\/.*/, /effect/]`
- **msgpack encoding**: `createUIEntityFromRecord` uses `@msgpack/msgpack` `decode()` — mock records must use `encode()` for entry fields
- **Module-level mocks**: `administrationStore` is imported at module level in several stores — `vi.mock()` it BEFORE importing the store under test
- **Promise-based mocks**: Mock `callZome` with `mockResolvedValue`/`mockRejectedValue` (it's Promise-based, not Effect)
- **Plain data across effect boundaries**: desktop zome calls cross Electron IPC, which cannot clone a `$state` proxy ("An object could not be cloned", #621); web and e2e never see it. Every payload goes through `toZomePayload` (`ui/src/lib/utils/zome-payload.ts`) at the raw client, pinned by INV9 in `tests/unit/seam/invariants.test.ts`; never hand a raw client or a new boundary a reactive value, and test one with `structuredClone`. Invariant 9 in `documentation/architecture/frontend-refactoring/00-unified-refactoring-design.md`
- **Path aliases**: `$lib` → `src/lib`, `@` → `src` (configured in `ui/vitest.config.ts`)
- **hREA service tests**: Need module mocks for `@valueflows/vf-graphql-holochain` and `@apollo/client/link/schema`
- **Sweettest**: run tests the way CI does, one case per process (`cargo test ... --test <target> -- --exact <case>`). The `bun run test:sweettest*` scripts run one case at a time, which is fine for a quick check. A bare `cargo test` at default parallelism fails on setup timeouts that are not bugs, and a setup failure locally (app install, database timeout, conductor start) is environment, not a result: re-run that case alone before concluding. `cargo test` also does **not** repack the DNA, so run `bun run build:happ` after any zome change or you are testing the previous wasm.
- **E2E suite**: one sandbox conductor + ONE shared agent identity per run; specs are an ordered journey (filename order) and each is standalone-runnable via the idempotent `ensure*` helpers. Selector gotchas (Skeleton tabs are `role="tab"`, two confirm-dialog mechanisms, original-vs-latest record surfaces, `ServiceTypeSelector` filter-first rule) are documented in `ui/tests/e2e/README.md` — read it before writing e2e tests

## Critical Requirements

### Nix Environment
Nix is required for anything that compiles or packs Holochain artifacts: `bun build:zomes`,
`bun build:happ`, `bun package`, and the sweettest suite. It is **not** required for the
front-end unit suite, despite what this file said until 2026-09-14: `@valueflows/vf-graphql-holochain`
is a prebuilt JavaScript package installed from npm (0.700.0-rc.0, published from hREA by CI with
provenance; the `vendor/` tarball it replaced is gone), and `cd ui && bun run test:unit` passes outside the shell (counts: `documentation/status.md`).
CI relies on that, which is why the frontend job takes two minutes rather than ten.
```bash
nix develop --command bun run build:happ   # needs Nix
cd ui && bun run test:unit                 # does not
```

### Port Management
A taken port may be somebody's running app. Look before stopping anything, and pick another port rather than kill a process you did not start:
```bash
ss -ltnp | grep :8880      # who holds the UI port
UI_PORT=8895 bun start:web # a second stack, beside the first
```

### hREA Integration
The hREA DNA is downloaded to `workdir/hrea.dna` on install, and re-downloaded whenever the file on disk does not match the sha256 pinned in `scripts/download-hrea.ts`. Bumping hREA means changing the tag and the digest there, together.

---

- Run the app when a change needs seeing or testing, always in a stack of your own and never in one somebody is using: `documentation/guides/web-dev-mode.md`, "Running it as an agent".
- NEVER sign the commits with your name. NEVER mention Claude in the commit messages.
