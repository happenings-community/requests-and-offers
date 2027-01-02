# Backend Zome Functions API

The backend function reference lives in the [zome specifications](../../zomes/README.md), one page per zome.
Each page has a "Coordinator externs" section listing every `#[hdk_extern]` of the zome with its signature, so the list is kept in one place.

| Zome | Reference |
|---|---|
| `users_organizations`, members | [Users](../../zomes/users.md) |
| `users_organizations`, organisations | [Organizations](../../zomes/organizations.md) |
| `administration` | [Administration](../../zomes/administration.md) |
| `service_types` | [Service Types](../../zomes/service_types.md) |
| `requests` | [Requests](../../zomes/requests.md) |
| `offers` | [Offers](../../zomes/offers.md) |
| `exchanges` | [Exchanges](../../zomes/exchanges.md) |
| `mediums_of_exchange` | [Mediums of Exchange](../../zomes/mediums_of_exchange.md) |
| `messaging` | [Messaging](../../zomes/messaging.md) |
| `misc` | [Misc](../../zomes/misc.md) |

All zomes belong to the `requests_and_offers` DNA.
The sources are under `dnas/requests_and_offers/zomes/coordinator/`.

## Errors

A zome function returns errors from `dnas/requests_and_offers/utils/src/errors.rs`: `CommonError` for the generic cases, and one enum per domain.
