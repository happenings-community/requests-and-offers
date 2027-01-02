# Summary

[Introduction](README.md)

---

# Overview

- [Project Overview](project-overview.md)
- [Architecture](architecture.md)
- [Status](status.md)
- [Quick Reference](QUICK_REFERENCE.md)
- [Codebase Documentation](CODEBASE_DOCUMENTATION.md)
- [Moss Integration](MOSS_INTEGRATION.md)
- [Documentation Index](DOCUMENTATION_INDEX.md)
- [The Progenitor Pattern](progenitor.md)

---

# Requirements

- [Requirements Overview](requirements.md)
- [Requirements Details](requirements/README.md)
- [Roles](requirements/roles.md)
- [Use Cases](requirements/use-cases.md)
- [Features](requirements/features.md)

## MVP

- [MVP Overview](requirements/mvp.md)
- [MVP Details](requirements/mvp/README.md)
- [MVP Features](requirements/mvp/features.md)
- [User Stories](requirements/mvp/user-stories.md)
- [Contact Display](requirements/mvp/contact-display.md)

## Post-MVP

- [Post-MVP Overview](requirements/post-mvp/README.md)
- [Exchange Process](requirements/post-mvp/exchange-process.md)
- [Matching System](requirements/post-mvp/matching-system.md)
- [Messaging System](requirements/post-mvp/messaging-system.md)
- [Reputation System](requirements/post-mvp/reputation-system.md)

## Ideas

- [Dispute Resolution](requirements/ideas/post-mvp-dispute-resolution.md)

---

# Technical Specifications

- [Technical Specs Overview](technical-specs.md)
- [Technical Specification Details](technical-specs/README.md)
- [General](technical-specs/general.md)
- [Action Hash Type Safety](technical-specs/action-hash-type-safety.md)
- [Component Library](technical-specs/component-library.md)
- [Development Features System](technical-specs/development-features-system.md)
- [Event Bus Pattern](technical-specs/event-bus-pattern.md)
- [History Revision Feature](technical-specs/history-revision-feature.md)
- [Medium of Exchanges](technical-specs/medium-of-exchanges.md)
- [Organization Contacts](technical-specs/organization-contacts.md)
- [Services Layer](technical-specs/services-layer.md)
- [State Management](technical-specs/state-management.md)
- [UI Structure](technical-specs/ui-structure.md)
- [UI Types](technical-specs/ui-types.md)

## API Reference

- [API Overview](technical-specs/api/README.md)

### Backend

- [Entry Types](technical-specs/api/backend/entry-types.md)
- [Link Types](technical-specs/api/backend/link-types.md)
- [Zome Functions](technical-specs/api/backend/zome-functions.md)
- [Integration](technical-specs/api/backend/integration.md)

### Frontend

- [Composables](technical-specs/api/frontend/composables.md)
- [Services](technical-specs/api/frontend/services.md)
- [Stores](technical-specs/api/frontend/stores.md)
- [Store Helpers](technical-specs/api/frontend/store-helpers.md)
- [Schemas](technical-specs/api/frontend/schemas.md)
- [Events](technical-specs/api/frontend/events.md)
- [Errors](technical-specs/api/frontend/errors.md)

## Zomes

- [Zomes Overview](technical-specs/zomes/README.md)
- [Users](technical-specs/zomes/users.md)
- [Organizations](technical-specs/zomes/organizations.md)
- [Users & Organizations](technical-specs/zomes/users_organizations.md)
- [Requests](technical-specs/zomes/requests.md)
- [Offers](technical-specs/zomes/offers.md)
- [Exchanges](technical-specs/zomes/exchanges.md)
- [Mediums of Exchange](technical-specs/zomes/mediums_of_exchange.md)
- [Service Types](technical-specs/zomes/service_types.md)
- [Administration](technical-specs/zomes/administration.md)
- [Messaging](technical-specs/zomes/messaging.md)

---

# Architecture

- [Architecture Overview](architecture/README.md)
- [hREA Integration](architecture/hrea-integration.md)
- [Validation and Known Limits](architecture/validation.md)
- [Exchange Record](architecture/EXCHANGE_RECORD.md)
- [Joining Membrane Management](architecture/MEMBRANE_MANAGEMENT.md)
- [Membrane Management, the Off-DHT Half](architecture/MEMBRANE_MANAGEMENT_OFF_DHT.md)
- [Conductor Inspector](architecture/conductor-inspector.md)
- [Frontend Refactoring Proposals](architecture/frontend-refactoring/README.md)
    - [Unified Refactoring Design](architecture/frontend-refactoring/00-unified-refactoring-design.md)
    - [One Application Runtime](architecture/frontend-refactoring/01-application-runtime.md)
    - [Store Coordination](architecture/frontend-refactoring/02-store-coordination.md)
    - [Store Import Boundary](architecture/frontend-refactoring/03-store-import-boundary.md)
    - [Entity Lifecycle States](architecture/frontend-refactoring/04a-entity-lifecycle-states.md)
    - [DHT Validation Status](architecture/frontend-refactoring/04b-dht-validation-status.md)
    - [Conductor Signals](architecture/frontend-refactoring/05-conductor-signals.md)
    - [Pure State Modules](architecture/frontend-refactoring/06-pure-state-modules.md)
    - [Development Message Log](architecture/frontend-refactoring/07-development-message-log.md)
    - [Implementation Plan](architecture/frontend-refactoring/08-implementation-plan.md)
    - [Pipeline Alignment](architecture/frontend-refactoring/09-pipeline-alignment.md)

---

# Guides

- [Guides Overview](guides/README.md)
- [Getting Started](guides/getting-started.md)
- [Installation](guides/installation.md)
- [Development Workflow](guides/development-workflow.md)
- [Architectural Patterns](guides/architectural-patterns.md)
- [Adopting 7-Layer Architecture](guides/adopting-7-layer-architecture.md)
- [Domain Implementation](guides/domain-implementation.md)
- [Effect-TS Primer](guides/effect-ts-primer.md)
- [Testing](guides/testing.md)
- [Continuous Integration](guides/continuous-integration.md)
- [Web Development Mode](guides/web-dev-mode.md)
- [Versioning](guides/versioning.md)
- [Project Board Automation](guides/project-board-automation.md)
- [Deployment](guides/deployment.md)
- [Running an Edge Node](guides/edge-node-setup.md)
- [Docker Compose Configurations](docker-compose-configurations.md)
- [Contributing](guides/contributing.md)

---

# Operations

- [Releasing](RELEASE.md)
- [The Automated Release Path](guides/release-automation.md)
- [Archived Manual Release Procedures](archive/release-manual.md)
- [Troubleshooting](TROUBLESHOOTING.md)
- [Release Notes Template](templates/release-notes-template.md)
- [Alpha 2 Network Reset Notice](releases/v0.6.0-alpha.2-network-reset.md)
