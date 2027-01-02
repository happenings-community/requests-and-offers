# Event Bus Pattern

Stores do not import each other to react to one another's changes: they publish and subscribe on an event bus.

## The bus the app uses

`storeEventBus`, in `ui/src/lib/stores/storeEvents.ts`, is a single instance of a plain class with a typed event map, `StoreEvents`.
`emit` and `on` are synchronous functions, and `on` returns the function that unsubscribes.
The event names, the API and the emitter helpers are in [Frontend Event System API](api/frontend/events.md).

```typescript
$effect(() => {
  const unsubscribe = storeEventBus.on('request:created', ({ request }) => {
    // update local state
  });
  return unsubscribe;
});
```

## The Effect version

`ui/src/lib/utils/eventBus.effect.ts` also offers an Effect-based bus.
No store uses it today; a test mock implements its service interface (`ui/tests/mocks/eventBus.mock.ts`).

- `EventBusService<T>`: `on`, `emit` and `off`, each returning an Effect that can fail with `EventBusError`. `on` succeeds with the Effect that unsubscribes.
- `EventBus<T>`: an abstract class. A subclass passes an identifier to the constructor and gets `Tag` (the `Context.Tag`) and `Live` (the `Layer`).
- `withErrorHandling(errorHandler?)`: a new bus that catches the errors of the first.

```typescript
// Illustration: `GreetingBus` is not part of the app.
class GreetingBus extends EventBus<{ greeted: { name: string } }> {
  constructor() {
    super('GreetingBus');
  }
}
const greetings = new GreetingBus();

const program = E.gen(function* () {
  const bus = yield* greetings.Tag;
  yield* bus.on('greeted', ({ name }) => console.log(name));
  yield* bus.emit('greeted', { name: 'Alice' });
}).pipe(E.provide(greetings.Live));
```
