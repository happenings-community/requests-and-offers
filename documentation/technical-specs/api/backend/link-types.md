# Backend Link Types API

The link types of each integrity zome, with what the coordinator links with them.
"Record" below means the action hash of a record, the original create unless said otherwise.
The sources are the `enum LinkTypes` of each crate under `dnas/requests_and_offers/zomes/integrity/` and the `create_link` calls of the coordinators.

## `users_organizations_integrity`

| Link type | Base -> target |
|---|---|
| `AllUsers` | `users` path -> user |
| `MyUser` | agent key -> user |
| `UserAgents` | user -> agent key |
| `UserStatus` | user -> status |
| `UserUpdates` | user -> a revision of it |
| `UserOrganizations` | user -> organisation |
| `AllOrganizations` | `organizations` path -> organisation |
| `OrganizationStatus` | organisation -> status |
| `OrganizationUpdates` | organisation -> a revision of it |
| `OrganizationMembers` | organisation -> user (tag: the writer's grant) |
| `OrganizationCoordinators` | organisation -> user (tag: the writer's grant) |
| `OrganizationContacts` | organisation -> user (tag: the contact's role) |

## `administration_integrity`

| Link type | Base -> target |
|---|---|
| `AllAdministrators` | `{entity}.administrators` path -> entity |
| `AgentAdministrators` | agent key -> `{entity}.administrators` path |
| `AllStatuses` | `{entity}.status` path -> status |
| `EntityStatus` | entity -> its current status |
| `StatusUpdates` | original status -> a revision of it |
| `AcceptedEntity` | `{entity}.status.accepted` path -> entity |
| `AgentGrants` | holder's key -> grant (tag: the grant's hash) |
| `AllGrants` | `grants.{role}` path -> grant (tag: the grant's hash) |
| `GrantRevocations` | grant -> revocation |

## `service_types_integrity`

| Link type | Base -> target |
|---|---|
| `AllServiceTypes` | `service_types` path and the `service_types.status.{pending,approved,rejected}` paths -> service type |
| `ServiceTypeUpdates` | original service type -> a revision of it |
| `ServiceTypeToRequest` / `RequestToServiceType` | service type <-> request |
| `ServiceTypeToOffer` / `OfferToServiceType` | service type <-> offer |
| `ServiceTypeToUser` / `UserToServiceType` | service type <-> user |

The request or offer end of these links is the revision that was written: each create and each edit links its own action, and an edit leaves the links of earlier revisions in place.

## `requests_integrity` and `offers_integrity`

The offers zome has the same types with `Offer` in place of `Request`.

| Link type | Base -> target |
|---|---|
| `ActiveRequests` | `requests.active` path -> the latest revision of an active request (an edit moves the link) |
| `ArchivedRequests` | `requests.archived` path -> request revision |
| `AllRequests` | declared; no coordinator creates one |
| `UserRequests` | user -> request |
| `RequestCreator` | request -> user |
| `OrganizationRequests` | organisation -> request |
| `RequestOrganization` | request -> organisation |
| `RequestUpdates` | original request -> a revision of it |

## `mediums_of_exchange_integrity`

| Link type | Base -> target |
|---|---|
| `AllMediumsOfExchange` | `mediums_of_exchange` path and the `mediums_of_exchange.status.{pending,approved,rejected}` paths -> medium |
| `MediumOfExchangeUpdates` | original medium -> a revision of it |
| `MediumOfExchangeToRequest` / `RequestToMediumOfExchange` | medium <-> request |
| `MediumOfExchangeToOffer` / `OfferToMediumOfExchange` | medium <-> offer |

As for service types, the request or offer end is the revision that was written.

## `exchanges_integrity`

See the table in the [Exchanges specification](../../zomes/exchanges.md#23-link-types).

## `messaging_integrity`

| Link type | Base -> target |
|---|---|
| `Inbox` | recipient's agent key -> encrypted message |
