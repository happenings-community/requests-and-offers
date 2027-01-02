# Frontend Event System API

Stores talk to each other through `storeEventBus`, a typed in-memory bus in `ui/src/lib/stores/storeEvents.ts`.

## Events

The `StoreEvents` type maps each event name to its payload.

| Domain | Events |
|---|---|
| `user` | `user:created`, `user:updated`, `user:loaded`, `user:synced`, `user:deleted`, `user:status:updated`, `user:accepted` |
| `organization` | `organization:created`, `organization:updated`, `organization:deleted`, `organization:status:updated`, `organization:accepted` |
| `administrator` | `administrator:added`, `administrator:removed` |
| `request` | `request:created`, `request:updated`, `request:deleted` |
| `offer` | `offer:created`, `offer:updated`, `offer:deleted` |
| `exchange` | `exchange:accepted`, `exchange:completed`, `exchange:cancelled` |
| `exchanges` | `exchanges:loaded` |
| `serviceType` | `serviceType:created`, `serviceType:updated`, `serviceType:deleted`, `serviceType:suggested`, `serviceType:approved`, `serviceType:rejected` |
| `mediumOfExchange` | `mediumOfExchange:suggested`, `mediumOfExchange:approved`, `mediumOfExchange:rejected`, `mediumOfExchange:updated`, `mediumOfExchange:deleted` |

## API

```typescript
import { storeEventBus } from '$lib/stores/storeEvents';

const unsubscribe = storeEventBus.on('serviceType:updated', ({ serviceType }) => {
  // react to the new revision
});

storeEventBus.emit('serviceType:updated', { serviceType });
unsubscribe();
```

The bus also has `off(event, handler)`, `clear(event)`, `clearAll()` and `getDebugInfo()`.
A handler that throws is logged and does not stop the others.

## Emitters

Stores emit through the helpers of `ui/src/lib/utils/store-helpers/event-helpers.ts`.
`createStandardEventEmitters(entityName)` gives `emitCreated`, `emitUpdated` and `emitDeleted`.
`createStatusAwareEventEmitters(entityName)` adds `emitStatusChanged`, which emits `{entityName}:status:changed` and, when the entity has a `status`, `{entityName}:{status}`.
The helpers build event names from `entityName`, so not every name they can emit is listed in `StoreEvents`.

```typescript
const eventEmitters = createStatusAwareEventEmitters<UIServiceType>('serviceType');
eventEmitters.emitCreated(serviceType);
```
