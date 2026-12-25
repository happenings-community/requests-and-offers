import { Schema } from 'effect';
import { ActionHashSchema, AgentPubKeySchema, TimestampSchema } from './holochain.schemas';

/**
 * What the six domain zomes say from `post_commit`: `administration`, `mediums_of_exchange`,
 * `offers`, `requests`, `service_types` and `users_organizations`. The contract is the Rust
 * `Signal` enum in each coordinator's `lib.rs`, the same five variants in all six.
 *
 * The enum is `#[serde(tag = "type")]`, and so is each zome's `EntryTypes`: an entry arrives as
 * `{ type: 'Request', ...its fields }`. `LinkTypes` has no fields, so it arrives as its name.
 *
 * `messaging` has its own union, `MessagingSignalSchema`: its signals come from another agent
 * and carry no action.
 */

/** The committed action. Only what a reader of a signal needs is checked. */
const SignedActionHashedSchema = Schema.Struct({
  hashed: Schema.Struct({
    hash: ActionHashSchema,
    content: Schema.Struct({
      header: Schema.Struct({ author: AgentPubKeySchema, timestamp: TimestampSchema }),
      data: Schema.Struct({ type: Schema.String })
    })
  })
});

/** An entry, by the name of its type. Its fields are the domain schemas' business. */
const AppEntrySchema = Schema.Struct({ type: Schema.String });

export const ZomeSignalSchema = Schema.Union(
  Schema.Struct({
    type: Schema.Literal('LinkCreated'),
    action: SignedActionHashedSchema,
    link_type: Schema.String
  }),
  Schema.Struct({
    type: Schema.Literal('LinkDeleted'),
    action: SignedActionHashedSchema,
    link_type: Schema.String
  }),
  Schema.Struct({
    type: Schema.Literal('EntryCreated'),
    action: SignedActionHashedSchema,
    app_entry: AppEntrySchema
  }),
  Schema.Struct({
    type: Schema.Literal('EntryUpdated'),
    action: SignedActionHashedSchema,
    app_entry: AppEntrySchema,
    original_app_entry: AppEntrySchema
  }),
  Schema.Struct({
    type: Schema.Literal('EntryDeleted'),
    action: SignedActionHashedSchema,
    original_app_entry: AppEntrySchema
  })
);
export type ZomeSignal = Schema.Schema.Type<typeof ZomeSignalSchema>;
