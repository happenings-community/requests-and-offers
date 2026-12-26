# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Release**: `scripts/progenitor-steward.ts update-profile` changes the steward's own name, bio, email or picture. The steward's profile shows in the member list and, with its name and email, under Contact the administrators, and `grant` could only set it once, as "Steward" with a placeholder email and no picture (`documentation/progenitor.md`).

### Known issues

<!-- An item leaves this list when the PR that fixes it merges. -->

Found in the alpha 2 dogfooding round on 21 November 2026 and still open once that round's fixes are in.
The enforcement limits are listed under Known gaps in 0.6.0-alpha.2 below.

- **Offers**: the "Generate a mocked offer" button on the offer form fails with a TypeError when no service type is ticked; filling the form by hand works ([#581](https://github.com/happenings-community/requests-and-offers/issues/581)).
- **Exchanges**: the proposal page labels a request's estimate "Hours offered" for the member answering it, and a zero estimate reads "estimated at none" ([#582](https://github.com/happenings-community/requests-and-offers/issues/582)).
- **hREA**: a request estimated at zero hours is mirrored with "Estimated time: 0 hours" in its Proposal note, while its Intent carries no hours ([#583](https://github.com/happenings-community/requests-and-offers/issues/583)).
- **My Listings**: a listing's latest revision hash is passed on as its `original_action_hash`; nothing visible breaks today, but a screen comparing it with a hash from elsewhere can miss after an edit ([#584](https://github.com/happenings-community/requests-and-offers/issues/584)).
- **Exchanges**: a Base Category medium such as Time Banking reads as "Gift, nothing owed" on an exchange; what it should mean is an open product question ([#585](https://github.com/happenings-community/requests-and-offers/issues/585)).
- **Messages**: a conversation row's "new" count adds exchange cards to messages, so one message after an exchange can read "5 new"; a label that tells them apart is proposed ([#586](https://github.com/happenings-community/requests-and-offers/issues/586)).
- **Exchanges**: a new interest does not reach the listing owner's open page; the owner sees it after a reload ([#588](https://github.com/happenings-community/requests-and-offers/issues/588)).
- **hREA, upstream, tracked for beta 1**: deleting a Proposal leaves its purpose index link behind; latent here, because the app sets no purpose.
- **hREA, upstream, tracked for beta 1**: updating a Commitment leaves the `all_commitments` index on its first revision; the app reads each Commitment's latest revision itself until it is fixed.
- **hREA, upstream, tracked for beta 1**: there is no way to find a Proposal by an external reference, so the app finds a listing's Proposals by the hash line in their note.

### Changed

- **Navigation**: My Listings now comes before My Exchanges, on the bar, in the menu drawer and among the home page's cards.
- **Platform**: the hApp moves from Holochain 0.7.0 to 0.7.3: `hdk` 0.7.3, `hdi` 0.8.3, the Nix shell's conductor, `hc` 0.7.3 and `lair-keystore` 0.9.0, `@holochain/client` 0.21.3 and `@holochain/hc-spin` 0.700.3 ([#571](https://github.com/happenings-community/requests-and-offers/issues/571)).
  The messaging zome's `recv_remote_signal` grant is written in the 0.7.3 capability shape (`CapGrant::new_zome_call_grant` with `GrantConstraint::Unrestricted`).
  The integrity zomes are rebuilt against `hdi` 0.8.3, so the DNA hash changes and this starts a new network.
- **Privacy**: the browser console no longer prints member data: names, profile fields, listing titles, or a status with its suspension reason, on the admin pages and in the stores behind every page; the member details window follows in [#656](https://github.com/happenings-community/requests-and-offers/pull/656) ([#670](https://github.com/happenings-community/requests-and-offers/issues/670)).

## [0.6.0-alpha.2] - 2026-11-23

### 🚀 Exchange on hREA and Platform 0.7

### ⚠️ Network reset

Alpha 2 moves to Holochain 0.7 and changes the DNA, so it starts on a new, empty network: profiles, organisations, requests, offers and exchanges from alpha 1 do not carry over. Alpha data stays disposable until the breaking-version migration lands (#144). Notice to testers: `documentation/releases/v0.6.0-alpha.2-network-reset.md` (#195).

### The network's first admin

The release network carries a progenitor key, and only that key can write a root admin grant, for as long as the key exists: guard the steward's keystore like a root credential (#600).
The desktop app generates a fresh agent key at install, so no desktop install can be the progenitor: the key belongs to a headless steward conductor, run by the team, and the release writes it into the hApp from the repository variable `PROGENITOR_PUBKEY`.
The steward installs first and creates its profile, which makes it the first administrator; each team member then installs the desktop app, creates a profile, and the steward grants them administrator (`documentation/progenitor.md`).
With the key in the DNA properties, validation refuses any root admin grant the key did not sign and write, from the app as published and from a modified client alike.
A joining member's profile is pending, whatever their node has received: on the 22 November rehearsal, a build without a key handed the seat to a joiner whose node had not yet synced, which is what #600 closed.
A test build with no key gives the seat only to the person who ticks "I am creating this network" when creating their profile.
Moss is out of scope for this release: Moss installs the same webhapp per group, every group would be keyed to the steward, and none would get an administrator, so Moss builds stay unkeyed.
Beta 1's Create Network flow (#95) is to bind the creator's own device key as the progenitor at install, with no steward; the join service and onboarding are to arrive with it.

### What testers should know

- **No tester keeps their old data.**
  Holochain 0.7 changes every DNA hash, so alpha 2 is a new network: everyone creates a profile again and is accepted again.
- **Expect breaking changes, and possibly network forks, before 0.6.0 final.**
  A later alpha can start a new network again, and alpha data stays disposable until the migration lands (#144).

### Known gaps

What alpha 2 does not yet enforce, most of it reachable only by a member running a modified client.
`documentation/architecture/validation.md` lists each one with the rest of the known limits, and the work that closes it.

- **Roles**: on a test build without a progenitor key, a modified client can still write itself a root grant, and so give itself any role; the release network is keyed and refuses it (#600).
- **Listings and the catalogue**: the latest version of a listing, a service type or a medium of exchange is read from a link nothing validates, so a modified client can make another member's listing show text of its own (#400, #234).
- **Statuses**: a member's current status is read from a link that validation checks only for its shape, so a modified client can make every reader that holds its link show another status as a member's current one.
- **Acceptance**: a modified client can remove a member from the accepted list.
  Wherever that removal has reached, the member's messages are hidden from every inbox, and the app refuses the listings and messages they try to send.
- **Exchanges**: the network checks only that a completion or a review is written by one of the exchange's two members, not that the exchange was accepted first, nor that each member writes at most one of each.
- **Cancellation**: either member can cancel an exchange at any stage, after both have completed and reviewed it too; the app offers Cancel only until both parts are done, so a completed exchange can be voided only from a modified client.
- **Administrators' edits**: an administrator's edit or archive of another member's listing can leave the old version on the active list, when the administrator's node has not yet received that listing's link.

### Platform

- **Holochain**: The hApp moves to Holochain 0.7 and hREA `happ-0.5.0-beta.1` (`a2c5fd40`, #295, closes #192)
- **hREA**: The GraphQL adapter `0.700.0-rc.0` was vendored as a release tarball (`3282e649`, #317, closes #316) and is now installed from npm, the tarball gone (`04aeee0d`, #455); `hrea.dna` is pinned by sha256 so a pin bump reaches existing clones (`e15b0e2a`, #290, closes #223)
- **Zomes**: chrono moves from 0.3 to 0.4 before the network reset, which changes the DNA hash (`bac79cf4`, #366, closes #305)

### Features

- **hREA**: Listings, exchanges and their completion are mirrored into hREA end to end (`30a7b7b6`, #255); the `exchanges` zome stays as the validated record under that mirror, and no alpha 1 exchange is migrated, because alpha 2 starts on a new network (`a83fda1b`, #402, closes #250)
- **Requests and Offers**: A listing names exactly one service type, and needs an approved service type before it can be published. Several services in one exchange belong on the agreement, as separate commitments. Not yet enforced in validation; tracked in #257 (`4992fb30`, #256)
- **Exchanges**: Either party may mark their part done first (`de9f2410`, #259)
- **Exchanges**: A quantity is an exact decimal string (`"12.50"`), not a float, in the zome and in the UI; validation refuses malformed values and a counter compares amounts as numbers. This changes the `Agreement` entry format, inside the alpha 2 network reset; hREA still receives a number, converted at one place until h-REA/hREA#382 lands (`093e56d7`, #475)
- **Exchanges**: A counter-proposal changes only quantities and timeframe (`d81bc7d3`, #341, closes #332)
- **Exchanges**: A counter records the proposal it answers and the decline that closed it, as the next action on its author's chain, enforced by validation; an `AgreementCounters` link lets the rounds be read forwards (`dea6bf01`, #343, part of #333)
- **Exchanges**: My Exchanges shows a negotiation as one card, with Group by and an All card (`89ca159a`, #345, closes #333)
- **Exchanges**: An open exchange page shows the other member's moves without a reload (`b9dceea9`, #340, closes #334)
- **Administration**: Applications are decided after reading them, with reasons, information requests and an admin contact (`a485d5a4`, #339, closes #331)
- **Messaging**: A cross-agent nudge substrate, one ActionHash per signal (`af5429c0`, #213, closes #253)
- **Network**: `get_network_info` names the DNA's integrity zomes (`219978e3`, #320)
- **Exchanges**: The interest dialog says "Get in touch", invites an introduction before a proposal, and closes with × (`d481f448`, #419, closes #368)
- **hREA**: Each completion's EconomicEvent fulfills its side's Commitment, so hREA records which promise a delivery kept (`04692616`, #439)
- **Development**: `bun start:web` runs the app in browser tabs, one URL per member, with Vite's hot reload (`1047000b`, #423); a reload on any route keeps the member's connection (`baf1d05c`, #430); `bun start` and `bun start:web` also open a graph inspector of every member's conductor (`583dac09`, #434), whose graph is clustered and fits itself (`d5be3152`, #474)
- **hREA**: A cancelled exchange ends its hREA Commitments (`984944a6`, #444)
- **Administration**: An hREA dashboard audits the mirror against R&O (`73416bff`, #421)
- **Administration**: The progenitor is told to accept their own membership (`480a2fd9`, #361, closes #358)
- **Administration**: Roles are grants the network validates: a `RoleGrant` gives one agent one role in one scope, a `RoleRevocation` withdraws it, and adding or removing an administrator and changing a status carry the grant they rest on: a `Status` entry and the accepted index carry it, while the link readers follow to a status's latest revision is checked only for its shape (see *Known gaps*) (`06c391bd`, #377)
- **Messaging**: Members have an encrypted inbox: a message's content is encrypted to each recipient's key; who wrote to whom, and when, stays public for the life of the network. A member must be accepted to send, and only an administrator may write to a member not yet accepted (`931311e2`, #301)
- **Messaging**: A message to the administrator role reaches every administrator, who work it together as a case (claim, release, hand over, note, complete, reopen). There is no interface for cases yet (`5ee9f1bd`, #304)
- **Messaging**: Read state and blocks live in the member's own app, not on the chain, and read receipts travel as signals, never stored (`b3084fe4`, #364)
- **Messaging**: Messages in the app: one conversation per person, with shared listings, interests and proposals as cards in it; Go to chat and an Interested in tab on My Exchanges; blocking; read receipts with an overall and a per-chat setting; and an unopened count in the menu (`dd5656bc`, #308)
- **Requests and Offers**: My Listings chooses its view with three count cards (active requests, active offers, archived) and lists compact cards, whose "N interested" chip opens to show who is interested and where each exchange stands; a menu of your own under your picture, and a Back that goes back (`6f1573fb`, #349, closes #344)
- **Users**: A profile, your own or another member's, in the design system's layout (`aff3b113`, #353, part of #350)
- **Navigation**: The bar reads Requests, Offers, My Exchanges, My Listings, Community, an envelope for Messages with the unopened count, the connection status, Admin and your picture; Service Types joins Community, and the open page is marked (`964987f0`, #521)
- **Administration**: The Admin button becomes a menu of the admin pages, with how many members and organisations are waiting to be accepted (`881b955c`, #411, closes #359)
- **Requests and Offers**: A listing's timeframe is typed: a preset, which is a turnaround counted from agreeing, or a window of calendar dates that validation checks ends after it is written, within 365 days, and does not start after it ends. A request or an offer can also publish an estimate of the task in hours, an exact decimal with zero allowed, and an amount it asks or offers in payment. This changes the request and offer entry formats, so it needs a network reset (`f5c799ad`, #380, closes #307, part of #370)
- **Exchanges**: An agreement's timeframe is typed and checked as a listing's is, and a counter compares timeframes as values. This changes the `Agreement` entry format, inside the same reset. A proposal starts from the listing's estimate as written, its amount when it is in the medium chosen, and its timeframe while that can still be met (`f5c799ad`, #380, closes #525)
- **hREA**: A Commitment's due date comes from the agreement's timeframe, counted from acceptance for a preset, or a window's end, and is written with the Commitment in one write (`f5c799ad`, #380)

### Security

- **Validation**: Creates and updates are validated on the record op in six integrity zomes (`ce8a3e8a`, #348, closes #347)
- **UI**: HTML in pop-up messages is sanitised (`e7bfd653`, #355, closes #211), and every toast is escaped before Skeleton renders it as HTML (`81875c28`, #418)
- **UI**: DOMPurify moves to 3.4.18, past the bypasses published against 3.3.1 (`93444f3e`, #530)
- **UI**: A typed link opens only when it is a web address (`9ce13eac`, #382), inside rendered markdown too (`551f157f`, #312)
- **Build**: Faker and the mock data stay out of the production build (`cae758a7`, #365, part of #363)
- **Build**: `Cargo.lock` moves the crates behind the Holochain 0.7 advisories to patched releases, and holds `quinn-proto` back until Holochain itself moves (`710f5560`, #557, part of #363)
- **Build**: `rustls-webpki` moves to 0.103.13 in `Cargo.lock` (`6a4f9c49`, #537)
- **Users**: Validation decides who may write `UserAgents` and `MyUser` links: only a User's author links agents to it, only to their own key, and `MyUser` runs from the author's key to the author's User (`11bcf7a4`, #473)
- **Validation**: Every role-gated write outside the administration zome carries the grant it rests on, and the network refuses an act by anyone never given the role. Requests, offers, interests and agreements need the author's member grant, and an organisation is updated by its creator, a coordinator of it, or an administrator. The release network is keyed to the steward (see *The network's first admin*), so only the progenitor's key can write a root grant there; on a test build without a key, validation accepts a root grant from any author and a modified client can still grant itself a role (`c3db8659`, #378)
- **Messaging**: A message carries its author's member grant, and validation refuses one that does not. On a test build without a progenitor key, a modified client can write itself a root grant and so a member grant; the keyed release network refuses it (`a677c286`, #412); validation refuses a ciphertext over 3,840 bytes, inside the 3,959 a recipient's keystore can open (`20c05eee`, #488)
- **Messaging**: A message to a role goes to the agents its live grants name, so a revoked administrator, an emptied roster or a roster link written by a modified client no longer changes who receives it (`c1784a45`, #520, closes #518)
- **Administration**: A temporary suspension's end is a timestamp that validation checks is after its writing; it was text nothing checked, and a malformed one made every later read of that status fail. This changes the Status entry format, so it needs a network reset (`e8b51aac`, #528)

### Bug Fixes

- **Administration**: a profile no longer makes anyone network administrator on a network with no progenitor key; the first administrator ticks "I am creating this network" on the profile form, which calls the new `claim_first_administrator` (refused once an administrator is visible, on a keyed network, or without a profile), and `can_claim_first_administrator` decides whether the box shows (#600). Two `UsersError` variants are added, which changes every integrity zome's wasm and so the DNA hash; the keyed release moves the network anyway
- **hREA**: An accepted exchange whose mirror never landed is mirrored again the next time the member who accepted it reads their exchanges, once a session, and never twice at once; a cancel that comes while its mirror is being written waits for it, then closes its Commitments. Both Commitments are checked before the Agreement is written, so a malformed one fails with a reason in words instead of hREA's bytes, and a failed mirror is logged with hREA's own reason (`3ad995ef`, #556, takes over #532)
- **hREA**: The admin audit page marks each Commitment finished or open, read from its latest revision; hREA's list returns the first, so a finished one showed as open (`a96af548`, #562)
- **hREA**: The admin's economic-flow graph fits its panel and zooms and pans like a whiteboard (buttons, Ctrl or Cmd with the wheel, a drag, the arrow keys), instead of a sideways scroll that cut off its left column; each node opens in the inspector on focus or a tap, not only on hover (`f6dba8b6`, #566)
- **hREA**: The admin's Test managers find a medium of exchange (every medium read "not found": they looked up a field mediums lack, and an approved medium is listed at a later revision than its specification's note names, so they now compare root hashes), show note hashes as short labels instead of a list of bytes, let their chips wrap, and give every coloured text a dark-mode shade that reads at 4.5:1 (`f6dba8b6`, #566)
- **hREA**: The admin's economic-flow graph names an edited listing's exchange instead of "(unknown listing)", which had also left its proposal and intents unmatched (`f6dba8b6`, #566)
- **hREA**: The admin's Proposals test manager finds an edited listing's source (it read "Source Missing"): it reads the listing's latest revision by the original hash the proposal is mapped under (`f6dba8b6`, #566)
- **Exchanges**: Every write that carries a payload is decoded (`499927c0`, #273)
- **Exchanges**: Interest actions are hidden from members who are not accepted (`4474f97e`, #336, closes #330)
- **Listings**: Offers, requests and their tables name every medium of exchange a listing accepts, instead of the first one or two and "+N more" (`28e8e2f1`, #563)
- **Exchanges**: On My Exchanges, an exchange and its Go to chat share one hover, and the four group counts start at the top of their cards (`28e8e2f1`, #563)
- **UI**: The navigation bar stays pinned to the top of the window while a page scrolls under it, as in the admin area and the design system; a focused element scrolls into view below it, not under it, and a long menu opened from the bar scrolls within the window (`ab7255d2`, #572)
- **Exchanges**: A counter keeps each quantity's unit; only the amount may change, enforced by validation (`279f9a64`, #422)
- **hREA**: A mirrored proposal publishes its intents; the link step had silently failed since the adapter has no `proposeIntent` (`42848be5`, #431)
- **hREA**: Every member picks the same seed Unit, so the Commitments two members write name one hours Unit (`e3c95711`, #443, closes #441)
- **hREA**: A request's estimated hours reach hREA in the hours Unit, not a label hREA rejected, so a request with hours is mirrored again (`b3a5fc8f`, #558)
- **hREA**: After a reload, a completion finds its agreement's mirror again and an acceptance is not mirrored twice (`f40f1b4d`, #437)
- **Exchanges**: The propose page names the other member, not the listing's author, when the author proposes to an interested member (`260887fa`, #436, closes #435)
- **Users**: Pending members are gated like rejected members (`4d836957`, #338, closes #335), and see their approval without a reload (`8f73606f`, #337, closes #329), also when their profile was created without its status in the same page load, a defensive case (`4eb7adb8`, #429)
- **Administration**: A temporary suspension lifts when its time runs out, not an hour before (`8254d40c`, #321)
- **Administration**: Grey text is readable in admin dark mode (`807da50a`, #351), the hREA test page's footer note included (`ab1a9419`, #448, closes #205)
- **UI**: Every store Effect the interface calls is run (`3aaded8d`, #395)
- **UI**: Alt+A no longer fires while typing, and the Admin button shows at once (`0627f26b`, #356, closes #206)
- **UI**: The network status shows the iroh relay, not the tx5 signal server (`f8687cdc`, #283)
- **UI**: The users and organizations lists take the page width, and the service type headers line up (`1e4736e8`, #389, part of #387)
- **Requests and Offers**: A listing stays in the list its status names, and archiving acts at the chain root (`7c45fb11`, #457); this holds on a node that already holds the listing's active link, such as its author's, while an edit or an archive made from another node can leave the old version on the active list (see *Known gaps*)
- **UI**: A save is announced once, by its form, and a failed one says so (`b7acda37`, #459)
- **Mediums of Exchange**: The store keeps the type the DHT holds, so a currency is no longer shown as Base (`109b7aa0`, #453)
- **Mediums of Exchange**: The wording says a base is a kind of exchange and a currency a unit people pay in, with no payment methods (`a5a9f15d`, #467); the listing forms always call the section Medium of Exchange (`8e950b8d`, #471)
- **Users**: A blocked member is told about their status, not about a missing profile (`a47b8d8d`, #392)
- **UI**: The loading screen gives an honest first-start wait (`9b2f5946`, #469); a spinner turns on one step through every wait, including the member's profile, the bar reaches 100% when a non-critical step is skipped, and Network Verification tries once more when a new install's first start-up keeps it waiting past 30 seconds (`ceb7f6cd`, #597)
- **Zomes**: Given a revision's hash, the seven latest-record reads return the latest version, and deleting an edited listing removes the whole listing, from the active and archived lists too (`dbd42041`, #487, closes #229)
- **Exchanges**: A member holds one live interest per listing, enforced by validation; a withdrawn interest does not count (`ed628e2e`, #362 with #492, closes #354)
- **Messaging**: A message is limited to 3 KiB, what the keystore can encrypt, and under Holochain 0.7 a refusal from the zome is shown as a refusal again, rather than waiting in the outbox (`20c05eee`, #488)
- **UI**: A chip's text wraps inside its background instead of running past it (`415dd056`, #515), the rule kept in the components layer (`40bef2d1`, #534)
- **UI**: Each nav bar's status dot opens its own network details, on the admin pages too (`7db2b546`, #522)
- **Administration**: The admin Users page moves a member between its lists as soon as a status is written, without a reload, and Retry Loading loads again after a failed load (`960e289e`, #524)
- **Exchanges**: A proposal its author has withdrawn can no longer be accepted or declined (`fc50275f`, #485, closes #484)
- **Exchanges**: The proposal page says calmly why it cannot open (no listing chosen, a link missing its type, a listing not found, or a read that failed) and offers ways on, instead of a red bar (`65ddd3ef`, #577); it says the proposal could not be prepared when a read after the listing fails, and Back leads to the listing or My exchanges when the page was opened directly (`9b161a45`, #590)
- **Exchanges**: Accept, Decline, Withdraw and Cancel read the exchange before they write, and say so when the other member has moved it on first, instead of showing a refusal; Decline, Withdraw and Cancel ask before they run, with the other member's name shown as text, and Delete on an offer or request page asks in the app rather than through the browser (`10addd93`, #579 with #591)
- **Users**: The approval is no longer queued behind the welcome dialog, which acceptance now closes, and the welcome dialogs say an administrator reviews the profile instead of promising an email and a meeting (`10addd93`, #579)
- **UI**: Dates read in one format, such as "21 Nov 2026, 16:38", the hREA test page aside, and every page titles itself through one helper (`10addd93`, #579)
- **UI**: The nav bar's menus work from the keyboard (Enter, Space and the arrows open them; arrows, Home and End move; Escape closes) and announce themselves to a screen reader, and their items are links the router follows (`8ad643f9`, #352, closes #204)
- **Administration**: The admin lists hold accepted members and organisations only, and a status an administrator writes stands until a read at least as new returns, so the minute re-read no longer moves a member back (`881b955c`, #411)
- **UI**: The drawer's counts read "9+" past nine, as the bar's do, with the full number in words (`9c8c3327`, #533)
- **Administration**: Admin pages stay put while the background check re-verifies admin status, instead of being rebuilt once a minute and losing what was typed (`7d746ad4`, #510, closes #508)
- **UI**: Cards and fields are drawn as the design system draws them (`08720168`, #551)
- **Navigation**: Requests and Offers stay in the bar on phones, and the bar fits (`85a8ea93`, #552)
- **UI**: Labels are drawn as the design system's pills (`19ba0c07`, #553)
- **UI**: Every page starts at the top of the window (`071f64e6`, #554)
- **UI**: Every list page has one header, and Requests and Offers follow the same layout as the other lists (`1043621e`, #555, part of #350)
- **UI**: Listings and most other pages sit in one centred column capped at 1280px; the exchange, proposal, conversation and organisation edit pages share a 768px reading column; service type and medium tags stay on one line, cut with an ellipsis when too long (`7fd6ffec`, #576); a tag name cut short shows in full above it on hover, and on keyboard focus where the tag is a link (`15ae19fa`, #589)
- **Administration**: Add administrator lists the members when the page is opened directly, and the administrators table takes a member in or out as soon as they are added or removed; the prerequisite wall names what is actually missing; a time preference reads "No Preference"; a pending first administrator is told to accept their own membership rather than wait; a zero time estimate is refused at the form, and one already stored reads as no estimate and opens blank (`1842751d`, #578)
- **hREA**: The admin hREA dashboard tells the truth about every exchange: each accepted exchange carries both Commitments (one that moves no resource names no resource specification), what a cancelled, declined or withdrawn exchange never reached reads "will not happen", Units are named, `ref:` notes carry base64 hashes, and an edit, archive or delete retires the listing's Proposals after a reload too (`fff8f33d`, #580); an edit writes no second Proposal when the old one could not be retired, the listing's hash is read from the note's mapping block only, and retirement runs one at a time (`58bdd91a`, #595)

### Performance

- **Zomes**: The list endpoints batch their latest-record reads and skip an item that fails (`3a3c8f53`, #390, closes #186, #233)
- **Validation**: Agent-activity ops are skipped in validate, and ops are flattened once (`64b0ba11`, #280, closes #279, #281)

### Refactoring

- **Exchanges**: The domain lands on the seven-layer architecture (`3950bf84`, #264, closes #251)
- **Validation**: Every reason a validation callback gives is a variant of its domain's enum, so a string reason no longer compiles through `invalid` or `verdict`; the wording of every reason is unchanged, and every integrity zome's wasm and the DNA hash change, inside the alpha 2 network reset (`b250479e`, #476)
- **UI**: The unused `effect-svelte-integration` module is deleted (`9b8108c1`, #540)
- **UI**: Eleven components nothing references are deleted (`484dae4b`, #542)
- **UI**: Four composables and a guard nothing references are deleted (`18ffc8fb`, #543)

### Documentation

- **Progenitor**: `documentation/progenitor.md` describes the keyed release: who holds the key, the repository variable, the commands that start the headless conductor and the steward's, and the order from the steward's install to the link going out
- **Release**: The release checklist sets `PROGENITOR_PUBKEY` before the tag and adds a per-release check that a second person joining on a fresh device is pending, with administration closed to them
- **Versioning**: The rule before 1.0, minor for breaking DNA changes and patch for the rest, with breaking changes batched (`documentation/guides/versioning.md`), and the alpha 2 network reset notice (`be951c66`, #385)
- **Architecture**: What validation enforces, and the known limits (`7333eedd`, #401)
- **Contributing**: The review rules are written down (`d852be25`, #293, closes #225)
- **Release**: The announcement is gated on a launched packaged build (`162ca5e4`, #271); a discussion form for release feedback (`d110f10b`, #294); the Homebrew cask is installed by full name for tap trust (`14666074`, #267); production checks: never on a Friday, the built app run before the tag, two peers checked before announcing (`f71f5aa4`, #447, part of #276)
- **Zome errors**: Zome errors come from `utils/src/errors.rs`, written down as a rule in `CLAUDE.md` (`23825ddc`, #472)
- **Installation**: A desktop network built without a progenitor key runs in development mode (`8ad45332`, #445); since #601 its first administrator ticks the first-administrator box rather than becoming admin with a first profile, and the release itself is keyed
- **Development**: The inspector's adapter contract, packaging options and a Nondominium trial (`15d069e8`, #446); the guides follow what `bun start` and `bun start:web` now launch, and the ports they take (`ff26c178`, #449)
- **Installation**: What development mode protects, what it does not, and the first-admin practice (`ca31467f`, #466); the release is now built keyed to the steward instead (#601)
- **Status**: The status page matches the alpha 2 tree (`725fe638`, #489, part of #415)
- **README**: The roadmap names what shipped, what is in progress and what comes later (`e65039c4`, #501)
- **Messaging**: The notes from the stack reviews, and that a block holds on this device only (`bd2b0d60`, #519)
- **Alpha 2 sync**: The documentation matches the alpha 2 code: 61 broken links fixed, renamed commands and scripts, the names in the front-end specs and the structs in the requirements (`72098ffe`, #477, part of #415)
- **Validation**: What the sealed reason trait guards, and three examples from before #476 brought up to date (`8e187dd1`, #531)
- **Architecture**: The refactoring counts are re-baselined at `f5c799ad` (`c8f3d915`, #538)
- **README**: Status, release, docs, license, stack and DeepWiki badges (`e9de91e0`, #536)
- **Alpha 2 sync**: The counts are measured in one place, `status.md`, with their commands; the `Zomes (unit tests)` job and the zome labels are documented, the commands that no longer exist are replaced, nine domains are named, every page is in `SUMMARY.md`, and the organisation name in the clone and issue links is corrected (`65166e85`, #567, closes #415)

### CI and Testing

- **Release**: A tag is refused unless the README's `release-ready` marker names its version, checked before the heavy suites, and the script tests fail while the marker and `package.json` disagree
- **Release**: A release is built with the steward's progenitor key, so no joining member can become network administrator on a desktop build (#600). `scripts/release-progenitor.ts` writes the repository variable `PROGENITOR_PUBKEY` into the `requests_and_offers` role of `workdir/happ.yaml` before the hApp is packed, and a tag push fails there when the variable is empty or not an AgentPubKey. A dispatch gets an `allow_dev_mode` input for dry runs before the key exists, never for a published release
- **Release**: `release-manifest.json` records the key under `network.progenitorPubkey`, `null` for a build without one
- **Release**: `scripts/progenitor-steward.ts` is the operator tool for the headless steward conductor: `keygen`, `install` (refuses a hApp not keyed for the agent), `grant` (the steward's profile, then administrator for each agent) and `status`
- **CI**: The fast checks run on every pull request and the heavy suites on demand (`bcd17fa4`, #262); the zome crates' own unit tests run (`6f798a2c`, #272); runners are pinned to ubuntu-24.04 with actions on Node 24 (`a201e5d2`, #282); `impl-issue-status` points at the In Review column (`feaa65e7`, #313)
- **Release**: A tag-triggered release chain with a gated build (`120ea83b`, #277)
- **Sweettest**: The scripts are fixed and `link_canonicalisation` runs in CI (`c9967fd4`, #298, closes #297)
- **Messaging**: A member put on the administrator roster by a modified client is sent no case, red on the code before #520 (`bedac6e1`, #523)
- **Exchanges**: The derived state and the exchange UI predicates are pinned by tests (`8ce42848`, #258)
- **Lint**: ESLint errors cleared in the files no open pull request touches (`922aeb07`, #450); the contrast test also reads Skeleton token pairs (`ab1a9419`, #448)
- **E2E**: The test conductor runs on its own network (`9b2d8b24`, #372); the onboarding connection probes can go red (`5ad458df`, #314, closes #252); the organisation is re-read after the update toast (`5fcdc272`, #275, closes #274); the offer form test accepts either Medium of Exchange heading (`5fed7656`, #470)
- **Architecture**: A ratchet test, so the refactoring counts may only go down (`33633f27`, #539)
- **Unit tests**: The exchange page is imported once, in a hook with its own timeout (`2d7c880b`, #544)
- **Release**: Every release is published as Latest, alphas included, so the alpha 2 tag shows as the repository's latest (`b60bf26d`, #502); the first-admin seat on a new desktop network is taken in the dry run, before the tag, and the desktop installers wait in a draft until it is held (`36fcff39`, #504)
- **CI**: A check warns when a pull request changes an integrity zome without `zome:integrity` and `breaking-change`, or a coordinator zome without `zome:coordinator` (`169743ed`, #560)

## [0.6.0-alpha.1] - 2026-09-14

### 🚀 Alpha Baseline Release

First release of the 0.6.0 alpha line, cutting the accumulated work on `dev` since `v0.5.2` (2026-04-30). Thirty-seven commits: a platform bump, the hREA integration finished, the interim exchange record, an end-to-end test suite that did not exist before, and a long run of correctness fixes around action hashes.

#### Features

- **Exchanges**: An exchange is recorded as six append-only entries (Interest, Agreement, Response, Completion, Review, Cancellation) with its state derived from which entries exist rather than stored. Each entry maps onto an hREA counterpart, so the record migrates rather than being replaced when the hREA-first design lands. Design note at `documentation/architecture/EXCHANGE_RECORD.md` (`7fa704c8`, #239)
- **hREA**: Full `happ-0.4.0-beta` integration, finished and tested, merging the earlier #177 and #178 work (`5e17a512`, #179)
- **Users**: Name entry split into separate "Given name" and "Family name" fields. The DHT struct is unchanged; the two values are concatenated at submit time, and a mononymous user enters `.` in the family field as an explicit declaration (`90e8ee8e`, #151, closes #139)
- **Navigation**: Contextual Alt+A navigation between the public and admin views (`630f1731`, #152, closes #55)
- **UI**: `MarkdownField` wrapper with a Preview mode, used across the description surfaces (`fd9326bd`, #159, closes #156)
- **Testing**: Real `AdminWebsocket` conductor manager and a core-flow suite, replacing the previous stubbed harness (`91d19afd`, #132)

#### Platform

- **Holochain**: Upgraded from 0.6.0 to 0.6.1, with hdk 0.6.1 and hdi 0.7.1 (`4c139637`, #171)

#### Bug Fixes

- **Zomes and UI**: Client action hashes are normalised to the update-chain root, so an entry edited more than once no longer loses its links (`005ecc92`, #184; `810880bc`, #236 at the `users_organizations` write sites, closes #187)
- **Administration**: Status history resolves from any hash in the update chain rather than only the original (`855ab9ca`, #212, closes #56)
- **Requests and Offers**: The owning organisation is read back onto a request or offer after save (`538aeebb`, #214, closes #115)
- **Security**: Reading DNA properties rejects unknown fields instead of silently ignoring them (`0f70bfa5`, #182)
- **Connectivity**: The status indicator reports network reachability rather than conductor liveness, so a running conductor with no peers no longer reads as healthy (`5123321d`, #215, closes #138)
- **Users**: The profile form discloses that contact details are visible to other members (`1db05477`, #220)
- **Forms**: A link typed but never added no longer saves silently as absent; the form refuses instead (`93ce9ad6`, #216, closes #133)
- **Forms**: The timezone selector is a proper combobox and closes on selection (`7d6ec8ae`, #160, closes #157; `0224b788`, #218, closes #217)
- **Markdown**: Scroll position is preserved after a toolbar action (`4fd22238`, #169, closes #155)
- **Navigation**: The "My Activity" section is named "Profile" (`0a1f650e`, #154, closes #142)
- **Nix**: macOS compatibility for the dev shell (`285728e0`, #153) and system OpenSSL for native sweettest builds (`27193d1e`, #180)
- **E2E**: Symlinked `node_modules` are served, so the suite runs from a worktree (`8bd5aa67`, #247)

#### Testing

- **E2E**: Full journey coverage across all eight domains, as an ordered suite where each spec is standalone-runnable (`eae3c8f3`, #173)
- **E2E**: A fast smoke-test layer for core route health, ahead of the full journey (`21da95af`, #175)

#### Documentation

- **mdBook**: Documentation site with GitHub Pages deployment (`e62c94b4`, `ed21f5a5`, `d7bbdfcd`)
- **Architecture**: Progenitor pattern documented (`2edbb831`, #145), joining membrane design v0.2.0 (`ff813a37`, #170), frontend refactoring programme (`1d3555a4`, #202), architecture paths corrected and membrane designs indexed (`bc0c0ac5`, #185)
- **Guides**: Edge node setup guide for operators running the `.happ` outside the desktop app (`f9a328da`, #123)
- **Status**: `status.md` refreshed, obsolete E2E task lists removed now the suite has shipped (`a45374a7`, `f872f7ff`)

#### Deployment

- **Desktop wrapper on Holochain 0.6.1**: the platform bump meant `hc` writes `bootstrap_url`, `signal_url` and `relay_url` into the app manifest, and a 0.6.0 conductor rejects the bundle on the first of them. The wrapper now takes its binaries from the official `holochain/holochain` releases (upstream `kangaroo-electron@afe8f04a`) and pins Holochain 0.6.1, and the webhapp extractor is back on the 0.6 line of `@holochain/hc-spin-rust-utils` at `0.601.5`. Without this the desktop builds fail before compiling (closes #260).

#### Notes for existing alpha testers

- **No data migration is required.** The name split is a form-level change only: the DHT `name` field is unchanged, and an existing profile opened for editing splits on the first space, with everything after it landing in the family field. Check it before saving if your name does not split that way.
- **The network is unchanged**: `dev-test-bootstrap2.holochain.org`, the same as v0.5.2.
- **The exchange record is interim.** It is deliberately not hREA-backed yet, and it will migrate onto hREA rather than being rebuilt.

---

## [0.5.2] - 2026-04-30

### 🐛 Patch Release

#### Bug Fixes

- **Organizations**: Fixed "No members/coordinators found" on updated organizations — `getLatestOrganization` was passing the update action hash instead of the original creation hash to member/coordinator link lookups; now resolves the true original hash from Update action records (closes #113) (`dac4e989`).
- **Kangaroo Electron**: Updated submodule with `hc-spin-rust-utils` fix, resolving Holochain spin issues in the desktop build (`6459f663`).

#### Testing

- **Organizations**: Added regression tests verifying `getLatestOrganization` correctly resolves the original action hash from Update records, preventing the "No members found" bug from reoccurring (relates to #113) (`458e4677`).

#### Maintenance

- **Community MVP Scope**: Removed Projects navigation, placeholder routes, and dead `UIProject` type — Projects-under-organizations will not be part of the MVP, avoiding user confusion with unimplemented stubs (relates to #117, #122) (`d30f4e11`).
- **UI Kit**: Added `hAppenings Requests & Offers UI Kit` companion artifact with full navigation, contact modal, and all screens working; fixes `onMount→$effect` Svelte 5 compatibility (`0908b027`).

---

## [0.5.1] - 2026-04-13

### 🐛 Patch Release

#### Bug Fixes

- **Requests & Offers**: Repaired active link management in `update_request` and `update_offer` — links were not being correctly tracked on edit, causing stale data on subsequent updates (`d079365c`)

---

## [0.5.0] - 2026-04-13

### 🔐 Progenitor Pattern & Sweettest Testing Release

#### Features

- **Progenitor Pattern**: Implemented a designated network creator (progenitor) pattern in administration and integrity zomes, ensuring secure network bootstrapping with a trusted first-admin (`a9b20ff5`, `7783bfd4`)
- **Sweettest Integration Tests**: Replaced Tryorama integration tests with Rust-native Sweettest framework for faster, more reliable backend testing (`ac923c4b`)
- **Action Hash Type Safety**: Enhanced action hash type safety with compile-time distinct types, preventing hash kind confusion at the type level (`9531abd4`)

#### Bug Fixes

- **Administration**: Restricted bootstrap first-admin registration to dev mode only, preventing accidental admin creation in production (`7c0ea571`)
- **Administration UI**: Fixed member and coordinator tables to use the `organization` prop directly, resolving stale data display (`c87ea476`)
- **Administration**: Addressed PR review feedback on progenitor administration flow (`e14e462d`)
- **Dev Server**: Fixed admin WebSocket connection with retry logic, correct relay URL stripping, and `127.0.0.1` binding (`ed4a30f5`, `256734f4`)
- **Dev Server**: Started `kitsune2-bootstrap-srv` before conductor creation to prevent race conditions (`c8dc6c64`)
- **Home Page 404 error**: Fixed the 404 homepage error and reload error on homepage in Kangaroo submodule
- **Build**: Added `.env.production` and hardened package script to ensure correct environment for release builds (`0aac8776`)

#### Refactor

- **Administration**: Removed `getRecord` helper, now using `getAllRevisionsForStatus` directly for cleaner data flow (`a9cd8bc6`)
- **UI**: Unified user profile design with organization profile layout and added responsive padding (`1c79c882`)

#### Testing

- **Progenitor Tests**: Added integration tests for progenitor pattern including non-progenitor first-user and admin revocation scenarios (`703fb647`, `cdc02458`)
- **Administration Tests**: Migrated admin management test to use progenitor bootstrap pattern (`422dbdbc`)

#### Documentation

- **Progenitor Pattern**: Updated administration and users specifications to document the progenitor pattern and network creation UX (`dc6ace97`, `ad6727dc`)
- **Sweettest Migration**: Replaced all Tryorama references with Sweettest across documentation (`7fd590f5`, `04f355ba`, `fa387130`)
- **README**: Added alpha status warning to set expectations for early adopters (`122056c5`)
- **Zomes**: Documented production vs dev-mode bootstrap distinction (`91d127eb`)
- **Action Hash Type Safety**: Documented the compile-time type safety feature for action hashes (`6b3c5a8b`)
- **hREA**: Added exchange privacy model and link architecture documentation (`56ac5865`)

#### Infrastructure

- **Default UI Port**: Changed default development UI port from 8888 to 8880 to avoid conflicts (`209b3776`)
- **Build Config**: Updated build configuration and lock file for Holochain 0.6 compatibility (`8f562216`)

## [0.4.0] - 2026-02-25

### 🚀 Weave/Moss Integration & Markdown Support Release

#### Features
- **Weave/Moss Integration**: Integrated Requests and Offers as a Weave Tool for Moss, with hybrid profile display, dedicated service/store extraction, and type-safe configuration (`3e3744d`, `c4c76eb`, `95424d9`, `0a0ce81`)
- **Markdown Support**: Added markdown rendering for descriptions and bios across the application (`309781b`)
- **Organization Contact Person**: Added contact person designation for organizations (`7241f88`)
- **hREA Proposal Mapping**: Completed Phase 1 hREA proposal mapping with CFN pattern, pending queue, and archived status (`2b10da4`)
- **ProfileDisplayService**: Added hybrid Moss/standalone profile display service (`c4c76eb`)

#### Bug Fixes
- **hREA GraphQL Alignment**: Aligned GraphQL layer with hREA v0.600 API contract (`9bace2c`)
- **Test Mock Alignment**: Aligned unit test mocks with actual HolochainClientService interface (`b47ef9f`)
- **Network Scripts**: Updated network scripts for standalone mode (`4520ef9`)
- **Progenitor Detection**: Fixed toolInstaller pubkey comparison for progenitor detection (`75bdcff`)
- **Admin Views**: Improved text contrast and use filtered data in admin views (`5133136`)
- **WebHapp Build**: Fixed TypeScript errors for webhapp build (`a9182a7`)

#### Refactor
- **Weave Architecture**: Extracted Weave/Moss concerns into dedicated service and store, consolidated config and assets into weave/ directory (`95424d9`, `b8f6bd4`)
- **ProfileDisplayService**: Restructured ProfileDisplayService and layout initialization (`ae1917e`)
- **Tests**: Removed dead code, unused helpers, and low-value tests (`6a26825`)

#### Documentation
- **Weave/Moss**: Added Weave/Moss integration technical specification and architecture documentation (`f8b1094`, `30743e5`)
- **hREA**: Documented GraphQL layer gaps, rewrote exchange process and reputation system for hREA-first architecture (`c0d4ce5`, `a42c37c`)
- **MVP Milestones**: Re-scoped chat, exchange, and reputation features into MVP milestones (`990b29e`, `3031e9a`)

#### Infrastructure
- **Network**: Bootstrap/signal servers changed to `dev-test-bootstrap2.holochain.org` for this release
- **Moss Curations**: Added Moss 0.15 tool list and curations for R&O alpha (`cf3f551`)

#### Known Issues
- **hREA Proposal Mapping**: The hREA proposal integration still has outstanding issues to fix before full completion

## [0.3.0] - 2026-01-13

### 🚀 Active/Archived Listings Management Release

#### BREAKING CHANGES

**Integrity Zome Modifications**:
- **LinkTypes Expansion**: Added `ActiveOffers` and `ArchivedOffers` to offers integrity zome LinkTypes enum for active/archived content management (`612a1f4`)
- **LinkTypes Expansion**: Added `ActiveRequests` and `ArchivedRequests` to requests integrity zome LinkTypes enum for active/archived content management (`612a1f4`)
- **Schema Evolution**: `Request` struct now includes mandatory `status: ListingStatus` field with `Active`, `Archived`, and `Deleted` states (`2216ff4`)
- **Migration Required**: Existing DNAs must be migrated to support new link types and status fields - see migration guide below

**Schema Changes**:
- `Request` struct: Added `status: ListingStatus` field with `#[serde(default)]` for backward compatibility (`2216ff4`)
- `Request` optional fields: `date_range`, `time_estimate_hours`, `time_zone`, `links` now use `#[serde(default)]` for better migration (`2216ff4`)
- `ListingStatus` enum: Added `#[default]` attribute to `Active` variant for automatic initialization (`2216ff4`)

**Migration Guide**:

**For Existing Deployments**:
1. **Backup Data**: Export all existing requests and offers before migration
2. **DNA Migration**: Reinstall hApp with new DNA version containing updated integrity zomes
3. **Status Assignment**: Existing records will be assigned `Active` status by default due to `#[serde(default)]`
4. **Link Migration**: New `ActiveRequests`/`ActiveOffers` links will be created for existing records during migration
5. **Validation**: Verify all existing data is accessible after migration and status transitions work correctly

**For New Installations**:
- No migration required - fresh installations will automatically use new schema
- All new requests/offers will have status field properly initialized to `Active`

#### Features
- **Active/Archived Management System**: Implemented comprehensive active/archived status management for requests, offers, and user profile listings with dedicated tab switchers and filtering (`612a1f4`, `291e167`, `cb01b62`)
- **Search Functionality**: Added search capabilities to organizations, requests, and offers listings pages for improved content discovery and filtering (`30cc6db`, `e1f5e1b`)
- **Listing Status Controls**: Added ListingStatus enum and status fields to requests and offers for better content lifecycle management with Active, Archived, and Deleted states (`2216ff4`)
- **Archived Content Protection**: Prevented editing of archived requests and offers to maintain historical data integrity and prevent accidental modifications (`99f91f6`)
- **Active/Archived Tab Switcher**: Added dedicated tab switchers to listings pages for easy navigation between active and archived content (`a2ecf5e`)

#### Bug Fixes
- **DHT Propagation**: Changed GetStrategy::Local to Network to ensure proper DHT data propagation across all agents for improved data consistency (`f697477`)
- **Update Operations**: Fixed preservation of creator and related data during update operations to prevent data loss (`287fb33`)
- **Edit Mode Forms**: Resolved service types and mediums population issues in edit mode forms for better user experience (`592029a`)
- **Record Type Handling**: Correctly handle Record return type in update functions to fix type mismatches (`f30e7ce`)
- **Creator Field Extraction**: Fixed authorPubKey extraction for creator field in serviceTypes store for proper ownership tracking (`d762421`)
- **Edit Permissions**: Implemented AgentPubKey fallback for edit permission checks to ensure proper access control (`e62788c`)
- **Category Names**: Corrected quote style in Medium of Exchange category name for consistency (`06c5e5b`)

#### Refactor
- **Component Organization**: Reorganized Medium of Exchange components to full directory name for better code clarity (`b2f8709`)
- **Category Wording**: Improved Medium of Exchange category wording for better user understanding (`725d5e7`)

#### Documentation
- **Startup Guide**: Enhanced application startup documentation with comprehensive setup instructions and troubleshooting (`39b0bca`)
- **Release Checklist**: Improved release checklist with v0.2.3 experience patterns and lessons learned for better release process (`244eef2`)

#### Build & Deployment
- **Kangaroo Update**: Updated kangaroo-electron submodule for v0.2.3 release with latest changes (`a4d9a51`)

## [0.2.3] - 2025-12-18

### 🚀 Development Features Enhancement Release

#### Features
- **Atomic Development Features Control**: Simplified development features system by removing environment-based modes in favor of atomic feature flags for granular control (`e43a6a8`)
- **Individual Feature Flags**: Development features now controlled independently via `VITE_MOCK_BUTTONS_ENABLED` and `VITE_PEERS_DISPLAY_ENABLED` environment variables (`e43a6a8`)

#### Refactor
- **Development Features Service**: Simplified DevFeatures Service to use atomic feature control only, removing complex environment mode dependencies (`e43a6a8`)
- **Environment Configuration**: Removed `VITE_APP_ENV` and `VITE_DEV_FEATURES_ENABLED` dependencies in favor of atomic feature flags (`e43a6a8`)
- **Build System**: Simplified build scripts to use single build configuration without environment mode requirements (`e43a6a8`)
- **Schema Validation**: Updated DevFeatures schema validation for atomic feature control only (`e43a6a8`)

#### Documentation
- **Quick Reference**: Updated development commands and environment variable documentation (`e43a6a8`)
- **Technical Specifications**: Enhanced development features system documentation with atomic control patterns (`e43a6a8`)
- **Context Analysis**: Added comprehensive DevFeatures Service context analysis memory (`e43a6a8`)

#### Build & Deployment
- **Kangaroo Electron**: Updated kangaroo-electron submodule for v0.2.3 CI/CD trigger with release branch updates (`8c66c82`, `1f801d3`)
- **Deployment Scripts**: Cleaned up deployment scripts to remove environment mode requirements (`e43a6a8`)

#### BREAKING CHANGES
- **Development Features Migration**: Development features previously controlled by environment modes now require individual configuration via atomic environment variables. Update `.env` files to use `VITE_MOCK_BUTTONS_ENABLED` and `VITE_PEERS_DISPLAY_ENABLED` flags instead of `VITE_DEV_FEATURES_ENABLED`.

## [0.2.2] - 2025-12-08

### 🔧 Holochain v0.6 Migration & Build Infrastructure Release

#### Features
- **NetworkStatusPopup Component**: Extracted reusable network status popup component from NavBar for improved component separation and code reusability (`27fa3c2`)

#### Technical Improvements
- **Holochain v0.6 Compatibility**: Complete migration to Holochain 0.6.0 with updated HDK (0.6.0) and HDI (0.7.0) across all zomes (`cc05890`, `c26067d`)
- **Nix Flake Support**: Added reproducible Nix builds with flake.lock and Holochain 0.6.0 compatibility (`35b9112`)
- **WASM Build Configuration**: Updated custom getrandom backend configuration for Holochain compatibility and improved build process (`35b9112`)
- **Deployment Infrastructure**: Updated kangaroo-electron submodule for Holochain v0.6 compatibility with latest dependencies (`83848f0`)

#### Refactor
- **Component Architecture**: Extracted NetworkStatusPopup component with comprehensive network status display and Kangaroo API integration (`27fa3c2`)
- **Build System**: Simplified build process by removing Tauri-specific scripts and updating dependency version specifications (`35b9112`)
- **DNA Manifest**: Updated web-happ.yaml configuration for Holochain v0.6 compatibility (happ_manifest → happ) (`83848f0`)

#### Dependencies
- **Holochain Framework**: Upgraded from 0.5.x to 0.6.0 across entire project (`cc05890`, `c26067d`)
- **Client Libraries**: Updated to @holochain/client ^0.20.0 and hc-spin-rust-utils 0.600.0 (`83848f0`)
- **Nix Infrastructure**: Added flake.lock for reproducible builds with Holochain 0.6.0 (`35b9112`)
- **Rust Dependencies**: Updated getrandom backend configuration for WASM compatibility (`35b9112`)

## [0.2.1] - 2025-11-19

### Infrastructure & Debugging Enhancement Release

#### Features
- **Bootstrap Server Update**: Migrated from `holostrap.elohim.host/` to production-grade `bootstrap.holo.host/` for improved reliability and performance
- **Enhanced Network Debugging**: Improved debugging screens with comprehensive bootstrap and signal server status indicators
- **Real-time Connectivity Tests**: Added server connectivity diagnostics with response time measurements and status badges
- **Connection Health Monitoring**: Enhanced NetworkStatusPopup with WebSocket status indicators and troubleshooting information
- **Server Diagnostics**: Added comprehensive server health checks and certificate validation displays

#### Technical Improvements
- **Production Infrastructure**: Upgraded to production-grade bootstrap server infrastructure for enhanced stability
- **Enhanced Error Handling**: Better connection failure detection and user-friendly troubleshooting guidance
- **Network Visibility**: Improved visibility into network connectivity health and server status
- **Debugging Tools**: Built-in connectivity testing tools for better issue diagnosis

#### Bug Fixes
- **Bootstrap Server Reliability**: Resolved connectivity issues with previous bootstrap server configuration
- **Signal Server Stability**: Improved WebSocket connection handling and status reporting
- **Connection State Management**: Enhanced connection state tracking and UI synchronization

#### Documentation
- **Troubleshooting Guides**: Added comprehensive guides for new debugging and connectivity features
- **Server Configuration**: Updated documentation with new bootstrap server configuration patterns

#### Testing
- **Connectivity Testing**: Enhanced testing infrastructure for bootstrap and signal server connectivity
- **Network Diagnostics**: Improved test coverage for network debugging features

## [0.2.0] - 2025-11-15

### 🚀 UI/UX Enhancement Release

#### Features
- **Connection Status Display**: Enhanced connection status with interactive popup for better user feedback and network diagnostics (`9224cb1`)
- **Modal Layering System**: Improved UI modal layering and reorganized user components for better visual hierarchy (`66957b1`)
- **Admin Dashboard**: Enhanced admin dashboard with improved reactivity patterns and user management interface (`f814ad1`)

#### Bug Fixes
- **ActionBar Reactivity**: Resolved ActionBar reactivity issues and implemented event-driven status updates for consistent UI state (`03ecd28`)
- **User Profile Deserialization**: Fixed user profile update deserialization error preventing proper profile updates (`a0f601c`)
- **Frontend Improvements**: General frontend stability improvements and error handling enhancements (`a0f601c`)

#### Refactor
- **Service Type Links**: Removed service type links from user entities to simplify data model and improve performance (`aeb7e7c`)
- **Obsolete Files**: Deleted obsolete `ui/src/index.html` file as part of cleanup efforts (`bffbb94`)
- **User Components**: Reorganized user components architecture and moved ProfileStatusIndicator to dedicated users directory (`66957b1`)

#### Documentation
- **Admin Dashboard Analysis**: Added comprehensive admin dashboard reactivity analysis and optimization documentation (`f814ad1`)
- **Build Configuration**: Documented build configuration optimizations and performance improvements (`f814ad1`)
- **Release Patterns**: Added v0.1.10 release patterns and session completion documentation for development workflow (`459e566`)

#### Testing
- **Store Events**: Enhanced store event system with improved type safety and error handling (`66957b1`)
- **User Management**: Improved user management testing with comprehensive scenario coverage (`66957b1`)
- **Administration**: Enhanced administration interface testing with better error simulation (`66957b1`)

#### Build & Deployment
- **Deployment Submodules**: Updated deployment submodules for latest desktop application releases (`bffbb94`)
- **Build Optimization**: Optimized build configuration for better performance and reduced bundle size (`f814ad1`)
- **Development Features**: Enhanced development features system with better environment management (`f814ad1`)

## [0.1.10] - 2025-11-05

### 🚀 Development Network Release

#### Features
- **Access Control Enhancement**: Implement comprehensive access control improvements and user experience enhancements (`c6e12ab`)
- **Network Diagnostics**: Enhanced network diagnostics and connection monitoring for improved reliability (`813d8c1`)
- **Error Handling**: Improved error handling and removed race conditions in user initialization (`e178383`)
- **Serena AI Integration**: Implemented Serena AI integration and cleanup deprecated deployment infrastructure (`e4eb503`)
- **Deployment Automation**: Added comprehensive Deployment Automation Skill with proven production patterns (`735e100`)

#### Documentation
- **Docker Compose Configurations**: Added comprehensive Docker Compose configurations for Holochain bootstrap server (`47f08b6`)
- **Deployment Process Documentation**: Replaced automated deployment guide with current working process (`f204170`)
- **Release Documentation**: Added comprehensive v0.1.9 release documentation and update deployment submodules (`0681c49`)
- **Release Checklist**: Updated RELEASE_CHECKLIST.md with v0.1.9 lessons learned and proven patterns (`5b82bc6`)

#### Bug Fixes
- **Homebrew Installation**: Resolved Homebrew installation npm dependency issue (`60c684c`)

#### Build & Deployment
- **Version Management**: Unified versioning across main repository and kangaroo desktop application (`a255879`)
- **Cross-Platform Builds**: Desktop applications building with manual upload strategy for maximum reliability following v0.1.9 success patterns
- **CI/CD Pipeline**: GitHub Actions builds for Windows, macOS (Intel & ARM), and Linux platforms

#### Network Configuration
- **Development Network**: Updated bootstrap and signal URLs to dev-test infrastructure for enhanced testing capabilities
- **Network Seed Management**: Updated to 'alpha-test-2025' for coordinated development testing
- **Infrastructure**: Utilizes dev-test-bootstrap2.holochain.org for coordinated development testing

## [0.1.9] - 2025-10-23

### 🚀 Cross-Platform Desktop Integration Release

#### Features
- **Desktop App Integration**: Enhanced cross-platform compatibility with Kangaroo desktop application for improved user experience (`4aac497`)
- **Deployment Infrastructure**: Restructured deployment scripts with git submodule integration for improved automation (`b83a231`)
- **Repository Management**: Added deployment repositories as submodules for unified development workflow (`e471570`)
- **Admin Interface**: Integrated user filtering and search capabilities in admin interface (`1d0e310`)
- **User Management**: Implemented comprehensive user search and filtering with documentation cleanup (`b5427fa`)
- **Network Information**: Exposed network seed information via misc zome for better diagnostics (`cba5bea`)
- **Architecture Simplification**: Removed application runtime abstraction layer to streamline service architecture (`e31c032`)

#### Bug Fixes
- **Admin Panel**: Resolved admin panel loading issues and theme persistence problems (`ba99cd2`)
- **Application Initialization**: Simplified application startup logic and improved Holochain connection reliability (`607c338`)
- **Service Types**: Resolved initialization race condition and improved connection management (`0c222b2`)
- **TypeScript**: Fixed compilation issues and improved error handling across application (`811244e`)

#### Refactor
- **Agent OS Framework**: Completed removal of legacy Agent OS framework files for cleaner codebase (`09872ea`, `f75656c`)
- **Service Type Simplification**: Enhanced test coverage following service type simplification (`5cd7814`)
- **Runtime Architecture**: Centralized dependency injection with unified AppServicesTag (`5890691`)

#### Documentation
- **Skills Framework**: Added comprehensive Claude Skills development framework with Effect-TS and Holochain patterns (`10a7f99`)
- **Product Documentation**: Complete Agent OS product documentation and kangaroo-electron minimal configuration specifications (`3aaa7b5`, `61c3545`)
- **Meeting Notes**: Updated development meeting notes and refined listings UI layout (`8c36026`)
- **Implementation Plans**: Added comprehensive implementation plans for network seed logging and deployment restructuring (`e968db1`, `1dc26ca`, `b83a231`)
- **Release Documentation**: Enhanced release checklists and documentation for systematic deployment process (`1061fce`, `5a25ce6`)

#### Testing
- **Test Infrastructure**: Enhanced test coverage and organization following architectural improvements (`4ea7aa2`)
- **Mock Services**: Updated mock services with new network information methods (`397d3e0`)

#### Build & Maintenance
- **Version Management**: Automated version bumping and webhapp build fixes (`56d57de`, `cc7293a`, `a1e2ac8`)

## [0.1.8-patch2] - 2025-10-08

### Features

- **Network Information API**: Implemented network seed information exposure via misc zome, enabling better network diagnostics, verification, and troubleshooting capabilities (`cba5bea`)

### Architecture

- **Service Layer Simplification**: Removed application runtime abstraction layer to streamline the service architecture, reducing complexity and improving maintainability (`e31c032`)

### Documentation

- **Network Seed Verification**: Added comprehensive implementation documentation for network seed logging and verification features (`e968db1`)
- **Release Process**: Created detailed RELEASE_CHECKLIST.md with systematic deployment procedures for consistent and reliable releases (`1061fce`)

### Fixed

- **TypeScript Build**: Resolved TypeScript compilation issues in webhapp build process (`56d57de`)
- **Type Safety**: Fixed all svelte-check errors and enhanced release documentation with environment variable requirements (`a1e2ac8`)

## [0.1.8-patch1] - 2025-09-29

### Build System Improvements

- **Fixed TypeScript Errors**: Resolved all svelte-check errors that were blocking the webhapp build process
- **Enhanced Release Documentation**: Updated RELEASE_CHECKLIST.md with comprehensive environment variable requirements for test mode builds
- **Improved Type Safety**: Fixed Effect-TS type errors in test files and store implementations
- **Build Infrastructure**: Enhanced build process to ensure test mode builds (no development features) work correctly

### Technical Fixes

- **Import Path Corrections**: Fixed incorrect relative imports to use proper package imports
- **Property Access Fixes**: Resolved TypeScript errors with dynamic property access using proper type casting
- **Test Infrastructure**: Enhanced test mocking with proper AppServicesTag implementations
- **State Management**: Fixed missing state variable declarations in Svelte components

## [0.1.8] - 2025-09-23

### Desktop Application Updates

The Kangaroo Electron desktop application has received significant improvements:

#### Network Setup System
- **New Network Configuration Flow**: First-time users are now guided through a network setup process that allows:
  - Creating a new network instance for your community
  - Joining an existing network via invitation link
  - Automatic network configuration persistence
  - Improved error handling and validation for network setup

#### Technical Improvements
- **Enhanced Network Invite System**: Implemented a comprehensive network invite system for easier onboarding of new community members (`c6c3234`).
- **Network Setup UI**: Added dedicated network setup interface with clear user guidance (`081a172`).
- **Error Handling**: Improved network setup error handling and validation for better user experience.
- **Build Configuration**: Fixed electron-vite build configuration for network setup HTML resources (`646f38d`).
- **Function Exposure**: Exposed necessary functions for onclick handlers in the UI (`d58d3f5`).

#### Deployment Process
- **Semantic Versioning Update**: Transitioned to simplified semantic versioning (0.1.8) from alpha versioning scheme.
- **Automated Release Pipeline**: Leveraging the comprehensive deployment system introduced in alpha.7 for streamlined releases.

### Notes
- Main application functionality remains unchanged from v0.1.0-alpha.7
- This release focuses on improving the desktop application experience, particularly for new users
- The network setup feature simplifies community deployment and member onboarding

## [0.1.0-alpha.7] - 2025-09-17

### Features

- Implemented simplified bulletin board MVP by removing complex exchange features while preserving core functionality for streamlined user experience (`ab46206`).
- Added streamlined contact modal system for simplified bulletin board with direct communication capabilities (`fe4ffec`).
- Enhanced accepted user validation at data layer for requests and offers to improve data integrity (`8541648`).
- Implemented comprehensive Phase 2 UI/UX enhancements for simplified bulletin board experience (`ed7bed0`).
- Added comprehensive automated deployment system for improved release management (`a2779b9`).
- Implemented separate response status tracking with reason system for exchanges (`cf44173`).

### Refactor

- Improved Effect-TS type safety in requests store and utilities for better code reliability (`1f70473`).
- Implemented comprehensive documentation reorganization and cleanup after MVP simplification (`30e701b`).
- Enhanced exchanges type safety and completed terminology migration across the system (`ec85e05`).
- Standardized TypeScript types and code formatting across components for consistency (`b83806d`).
- Completed namedCells migration for multi-DNA test reliability and improved testing infrastructure (`714b3d0`, `548c48f`, `3b11d22`).
- Modernized testing infrastructure and dependencies for better development experience (`3b11d22`).

### Fixed

- Resolved Issue #57 with successive profile updates and hash preservation for improved user management (`2866c9f`).
- Fixed administration action hash chain traversal in status management system (`1fdeff0`).
- Enhanced user auto-acceptance behavior in testing infrastructure (`5d0e1fe`).

### Testing

- Aligned test infrastructure with simplified bulletin board MVP for consistency (`5051764`).
- Enhanced testing infrastructure with comprehensive administration test coverage (`5d0e1fe`).
- Implemented namedCells migration for improved multi-DNA test reliability (`548c48f`).

### Documentation

- Restructured AI rules and added Windsurf integration with UI access control enhancements (`7ab32f3`).
- Added project board configuration and DNA ordering diagnostics for better tooling (`3fdc129`).
- Implemented comprehensive documentation reorganization after MVP simplification (`30e701b`).

### Maintenance

- Migrated from bun.lockb to bun.lock format and improved UI consistency (`e306fb3`).

## [0.1.0-alpha.6] - 2025-08-22

### Features

- Implemented comprehensive exchanges functionality with response management, approval/rejection system, and duplicate prevention across the entire workflow (`a1f5de7`, `10c79fc`, `060f991`, `9040dd5`, `541deed`).
- Enhanced bidirectional response management with improved UI and agent-specific filtering for exchanges (`060f991`, `9040dd5`).
- Added singleton store pattern for exchanges to prevent duplicate responses and improve state consistency (`10c79fc`).
- Enhanced organizations domain with legal name field requirements and Exchange Coordinator role clarity (`50ff94f`, `6b4dba5`, `9380d75`).
- Implemented comprehensive service type management with filtering, status tracking, and table layout conversion (`9562f42`, `85bee1e`).
- Added enhanced mediums of exchange UI components and improved type system with selector UX improvements (`8da77e0`, `e69484a`).
- Implemented comprehensive connection management and status monitoring system with resilience improvements (`416f2d7`, `4c788dd`).
- Added Effect-first SvelteKit layout implementation milestone with complete architecture integration (`bf85f8e`).
- Implemented domain initialization lock system to prevent Holochain race conditions during startup (`2b39116`).
- Added centralized runtime error system with Effect-first layout integration for improved error handling (`86f19cb`).
- Implemented comprehensive Application Runtime Layer for Effect-first architecture pattern (`b4b9dc7`).
- Added Effect-SvelteKit integration utilities for seamless Effect-first application development (`9be9421`).
- Introduced comprehensive GitHub project management command with intelligent automation capabilities (`643ee5b`).

### Refactor

- Simplified exchange response mapping and improved code formatting consistency across the exchanges system (`4e74b95`).
- Renamed exchange proposal to exchange response across the entire system for better clarity (`24475be`).
- Simplified exchanges workflow architecture by removing complex cancellation and event systems for cleaner implementation (`3ac3abd`).
- Standardized domain stores with centralized helper patterns for improved code organization (`7ab3d7f`, `ca7f432`).
- Pivoted to native Holochain exchange implementation for Alpha 6, removing hREA dependencies for simpler architecture (`2ac892d`, `0745fdc`).

### Fixed

- Improved exchange timestamp consistency and external call reliability for better system stability (`36726d0`).
- Enhanced connection resilience and admin status preservation during network issues (`4c788dd`).
- Fixed import paths and code formatting cleanup across service types components (`e66baba`).

### Testing

- Added comprehensive tests for MediumOfExchangeSelector and ServiceTypesTable components with full coverage (`764ade9`).
- Implemented complete unit test suite for exchanges service and store layers with comprehensive scenarios (`61c3575`).

### Documentation

- Added implementation plan for meeting 11-08-25 fixes with detailed task breakdown (`4aab236`).
- Created comprehensive Exchange Process feature documentation with complete workflow specifications (`fe621fa`).
- Completed Effect-TS architecture documentation milestone with comprehensive patterns and guidelines (`905c55a`).
- Enhanced documentation-first approach and standardized development guidelines across the project (`e36cd2e`).
- Implemented comprehensive documentation restructure and enhancement for better developer experience (`8934edc`).
- Added comprehensive Kangaroo Electron deployment process guide for desktop applications (`c25d9da`).
- Expanded hREA entity mapping plan with comprehensive proposal and intent infrastructure documentation (`1dfd7f4`).

### Maintenance

- Migrated to PostCSS and improved development tooling for better build performance (`4223375`).
- Enhanced documentation cleanup with improved whitespace and formatting consistency (`51157c0`).

## [0.1.0-alpha.5.1] - 2025-07-29

### Fixed

- Enhanced Holochain connection reliability with exponential backoff retry logic (`edcefbb`).
- Improved error handling during application initialization for better startup experience (`edcefbb`).
- Better loading UI with troubleshooting guidance for network timing issues (`edcefbb`).
- Robust recovery from network problems and conductor timing issues (`edcefbb`).

### Desktop Apps

- Complete cross-platform asset build for Windows, macOS (Intel & Apple Silicon), and Linux distributions.
- Updated Homebrew formula to version 0.1.0-alpha.5.1 with new SHA256 checksums.
- All Alpha 5 desktop applications remain fully compatible with reliability improvements.

## [0.1.0-alpha.5] - 2025-07-29

### Features

- Introduced Avatar Utilities and Guard Composables patterns for enhanced user experience with consistent avatar management and reactive access control using Svelte 5 runes (`3aff6a3`).
- Added UserAccessGuard component and useUserAccessGuard composable for improved user access management and better state handling (`3aff6a3`).
- Implemented UserAvatar component with consistent avatar display and fallback placeholder functionality (`3aff6a3`).
- Enhanced PrerequisitesGuard component with improved state management and error handling (`3aff6a3`).
- Expanded E2E test coverage with comprehensive Holochain integration including realistic data generation, admin workflows, and complex user journey tests (`47fb5a4`).
- Added comprehensive medium of exchange management in admin panel with full CRUD operations and validation (`47fb5a4`).
- Introduced cross-entity relationship tests and data integrity validation for improved test coverage (`47fb5a4`).
- Enhanced service type details handling with better UI components and improved error management (`38dcb52`).
- Implemented comprehensive hREA integration with event-driven user-to-agent mapping and enhanced GraphQL mutations (`5b50e7b`, `abb7e96`).
- Added comprehensive documentation for codebase navigation and medium of exchanges functionality (`fe1cbbe`, `9907be7`).
- Implemented complete Medium of Exchange zome with full CRUD operations, suggestion system, and hREA Resource Specification mapping (`3d05325`, `c1102cb`, `7c29457`, `17bf8f6`).
- Integrated hREA (Holochain Resource-Event-Agent) framework with auto-sync for Service Types, complete agent mapping system, and GraphQL mutations (`d35c3f6`, `b0bda95`, `d368815`, `abb7e96`).
- Added PrerequisitesGuard component for service types and mediums of exchange validation with comprehensive status checking (`2f67d94`).
- Enhanced user interface with new dropdown navigation components and improved user experience (`0f6d83c`).
- Implemented comprehensive organization retrieval functionality with enhanced error handling (`9765bc8`).
- Added Effect-TS integration across components for improved asynchronous handling (`340d72d`).

### Refactor

- Replaced E.runPromise with standardized runEffect utility across all components for consistent Effect-TS integration and improved error handling (`91ff74f`).
- Polished UX and navigation interface before alpha 5 release with enhanced user feedback and streamlined component interactions (`b02d73f`).
- Enhanced dark mode support across offers and requests components with improved color contrast and user feedback (`727762c`).
- Improved OffersTable and RequestsTable with Medium of Exchange display and better layout visibility (`727762c`).
- Updated service types management for improved mode handling and reactivity (`38dcb52`, `661e60c`).
- Enhanced user interface components with better error handling and improved asynchronous operations (`dfa8370`).
- Streamlined request form management with improved composable patterns and submission process (`f070be1`, `108c83a`).
- Enhanced service type loading and error handling with better store interactions (`f7c9525`, `a5712ab`).
- Improved offers management with enhanced state handling and error management (`5bbc5cc`).
- Restructured OfferForm component for improved layout and functionality (`9e47f0d`).
- Enhanced status history handling with improved data structure and event-driven updates (`7d8b6ff`).
- Streamlined HolochainClientService logic and improved hREA store documentation (`f449103`).
- Enhanced error handling system with standardized patterns across domains (`b2ddbd9`, `17a8c76`).
- Major architectural transformation to unified Effect-TS 7-layer pattern with standardized service layer, store factory functions, and comprehensive error handling (`108c83a`, `06489f1`, `e9f8695`).
- Complete store standardization with 9 helper functions across all domains including cache sync, event emission, and loading state management (`fb52766`, `424964a`, `1c006ec`).
- Enhanced service types store with comprehensive utility functions and error handling patterns (`4a777b3`, `0a1bb65`).
- Improved Holochain client integration with better error handling and connection management (`4142e2d`).

### Testing

- Added comprehensive E2E test coverage with Playwright integration including admin workflows, user journeys, and complex scenarios (`47fb5a4`).
- Implemented realistic data generation and Holochain data seeder for comprehensive testing (`47fb5a4`).
- Enhanced integration tests with improved Effect library handling and better mock services (`f9af1d6`).
- Added unit tests for hREA service and store with comprehensive Effect-TS coverage (`581a158`).
- Introduced developer tools with TDD test page for status history verification and debugging (`8e90193`).
- Enhanced testing documentation with improved test commands and coverage guidelines (`865adfc`).

### Fixed

- Resolved Svelte 5 state proxy serialization errors by sanitizing arrays with spread operator to prevent "An object could not be cloned" errors (`8e90193`).
- Fixed status history bugs with frontend workaround for backend limitations, ensuring complete chronological display (`8e90193`).
- Improved reactive status history updates with proper event bus integration and real-time status changes (`8e90193`).
- Fixed EntityStatusHistory method for proper statuses retrieval and enhanced data handling (`a6a131b`).
- Enhanced request form and service type handling with better error management and validation (`f7c9525`).
- Corrected user and administration store interactions for proper user status management (`e8557cf`, `47fb5a4`).
- Updated user creation logic to utilize proper onSubmit function and improved form handling (`aa4fd06`).
- Improved navigation alignment and added comprehensive store documentation (`730a1c4`).
- Fixed method calls and improved TailwindCSS class consistency across components (`35af90e`).
- Resolved component initialization timing and formatting issues for better reliability (`60525a6`).
- Updated app source path handling in misc.test.ts for proper test execution (`d6f7ec1`).

### Documentation

- Added comprehensive documentation index for project navigation with detailed codebase documentation (`9907be7`).
- Enhanced medium of exchanges feature documentation with complete implementation details (`fe1cbbe`).
- Updated CLAUDE.md with implementation status and standardized store helper functions documentation (`a540ea6`).
- Introduced Effect-TS coding guidelines and enhanced composable patterns documentation (`544a0a3`).
- Added comprehensive testing documentation with E2E Playwright Holochain integration plan (`47fb5a4`).
- Enhanced hREA integration documentation with comprehensive tutorial and implementation details (`f752650`).
- Updated architecture and status documentation to reflect unified Effect-TS integration (`9ada67d`).
- Added comprehensive store event bus guidelines for Svelte stores (`4b0b013`).
- Updated project overview and technical specifications for clarity and current state (`f449103`).

### Dependencies

- Updated Cargo.lock and package.json for improved compatibility and security updates (`dd060eb`).
- Enhanced dependency management across zomes with updated Cargo.toml files (`dd060eb`).

### Maintenance

- Removed outdated workflow documents and obsolete migration plans for cleaner project structure (`318f62a`, `36b95f2`).
- Enhanced project documentation structure and removed obsolete files (`36b95f2`).
- Cleaned up unused code and enhanced component functionality across the application (`661e60c`).
- Updated ESLint configuration and improved development tooling (`47fb5a4`).
- Enhanced Vite and testing configurations for better development experience (`47fb5a4`).

## [0.1.0-alpha.4] - 2025-06-16

### Features

- Implemented comprehensive service type status management and moderation system with pending, approved, and rejected states (`1c43756`, `26fb4c5`, `5cd2e36`).
- Added complete tag-based discovery functionality for offers and requests, enabling users to find content by tags (`afbbc91`).
- Introduced tag-based search and filtering system for service types with autocomplete and tag cloud components (`d33427c`).
- Enhanced PromptModal component with password visibility toggle and caps lock detection for improved user experience (`5cc9ac2`, `c97abd3`).
- Implemented service type suggestion workflow allowing users to contribute to the platform taxonomy (`3198c2f`, `024c606`).
- Added comprehensive ServiceType management UI with ActionBar and Grid components for better organization (`761d1bd`).
- Introduced mocked service type generation for testing and development purposes (`024c606`).
- Enhanced TimeZoneSelect component with auto-selection capabilities across all forms (`4f2a3f3`).
- Added direct approval and deletion capabilities for rejected service types in admin interface (`3f48377`).
- Implemented user acceptance verification for service type suggestions (`2a43898`).

### Refactor

- Major restructuring of service type management interface using composable patterns and focused components (`761d1bd`).
- Enhanced service type store with comprehensive state management for pending, approved, and rejected states (`e338948`, `26fb4c5`).
- Improved navigation components to reflect new service types structure replacing projects (`e338948`).
- Streamlined service type UI components with better error handling and reactivity (`26fe780`).
- Reorganized admin service type pages to show only approved types with pending count indicators (`3f48377`).

### Testing

- Added comprehensive test suite for service type status management including user suggestions, admin moderation, and access control (`5cd2e36`, `aadbec1`).
- Implemented extensive tag-related functionality tests covering search, filtering, and statistics (`258bb3f`).
- Enhanced integration and unit tests for service type management and tag discovery features (`26fe780`, `afbbc91`).
- Added component tests for ServiceTypeModerationTable and ServiceTypeSuggestionForm (`aadbec1`).
- Introduced comprehensive tag-based discovery tests for cross-zome functionality (`afbbc91`).

### Fixed

- Improved service type management UI reactivity and data loading with parallel fetching (`26fe780`).
- Enhanced administrator removal method to accept multiple agent public keys (`67fcfbe`).
- Fixed service type deletion to properly handle removal from all state arrays (`3f48377`).
- Improved service type suggestion flow with proper user acceptance checks (`2a43898`).
- Enhanced page visibility detection to refresh data when returning to service types pages (`26fe780`).

### Documentation

- Updated service types zome specification with cross-zome interaction details and testing status (`62eae26`).
- Refreshed project overview and technical specifications to reflect service types implementation (`62eae26`).
- Updated task lists and status documentation with completed features and remaining work (`62eae26`).
- Enhanced testing guidelines and added new task lists for tag search functionality (`258bb3f`).

### Maintenance

- Updated package dependencies and cleaned up obsolete files (`5cd2e36`).
- Enhanced ESLint configuration for tests directory (`5cd2e36`).
- Improved Vite configuration to support top-level await with ES2022 target (`505d7ec`).

## [0.1.0-alpha.3] - 2025-06-05

### Features

- Implemented comprehensive ServiceType management system with new coordinator and integrity zomes (`082a4f4`, `374cdcd`).
- Added ServiceType selection integration in Request and Offer forms (`039962d`).
- Introduced ServiceTypesGuard component for request and offer creation validation (`f27e277`).
- Enhanced ServiceType management with new UI components and DHT integration (`97ac32a`, `dee49e6`, `700e1f3`, `cd318fb`, `f78bc14`).
- Introduced Effect Schemas for robust form validation and data handling (`9357474`).
- Added service_type_action_hashes to Request/Offer entities (relates to #39) (`ce7d686`).

### Refactor

- Major transition from capabilities/requirements to service type integration across offers and requests (`7af63bd`, `6235ad3`).
- Enhanced request form and store functionality for improved user experience (`a010bec`).
- Improved offer management and service type integration (`55fdc0f`, `f157e60`).
- Streamlined service integration and enhanced error handling across services (`9ccf6d9`).
- Enhanced user management with service type integration (`17f002e`).
- Improved time and contact preference handling across components (`6535b81`).
- Enhanced modal structure and styling for improved user experience (`387b1ed`).
- Restructured ServiceTypeSelector integration and removed legacy components (`87bcc7c`, `43ca95d`).
- Enhanced ServiceType UI integration and error handling (`0e38c93`, `de1cd97`).
- Consolidated test configurations and fixed import paths (`20fbebd`).
- Reorganized AI documentation and updated gitignore (`3252d4f`).
- Enhanced organization error handling and return types (`72937de`).
- Removed unused StoreEventBusLive from offers and requests stores (`2c5f016`).

### Testing

- Enhanced integration tests for offers, requests, and service types (`60497e6`).
- Implemented offers-requests interaction tests with improved EventBus mock (`845db2c`).
- Fixed Effect TS usage in integration tests (`acee6ea`).

### Fixed

- Updated logo references across components and added new logo asset (`e286192`).
- Improved request store and UI components error handling with service type integration (`bed932c`, `8d1fb47`).
- Aligned service type entity references (`f1ca7a3`).
- Improved event emission logic and enhanced error handling in stores (`0a3f9a7`).
- Streamlined HolochainClientService and ServiceTypesService integration (`4eac252`).
- Updated task lists and fixed TypeScript errors in components (`4f5e4f1`).
- Updated package.json scripts and removed obsolete task documentation (`5366eaa`).

### Dependencies

- Updated thiserror from 1.0.69 to 2.0.12 (`24a4ecb`).
- Updated Rust and JavaScript dependencies (`ba13621`, `d4cb859`).

### Documentation

- Added implementation plan for Dynamic ServiceType DHT Entry (`fdb528f`).
- Updated CHANGELOG and documentation for version 0.1.0-beta.2 (`40dcab0`).

### Maintenance

- Aligned import paths with SvelteKit conventions (`f72b569`).
- Removed legacy rule files and updated .gitignore (`e3a4321`).

## [0.1.0-alpha.2] - 2025-05-07

### Features

- Introduced Event Bus using Effect TS for improved state management across the application (`d14069d`).
- Enhanced Request and Offer structures with new fields and validation logic (`7b9f0bf`).
- Integrated Luxon for consistent date/time handling and timezone support (`c78db00`).
- Added new form components for User and Organization management (`576a971`, `82e1fe6`).
- Completed implementation of Request/Offer features for Issue #38 (`8d89f28`).
- Enhanced UI components with responsive patterns and optimizations (`78cfc23`).

### Refactor

- Migrated project tooling from `pnpm` to `bun` for improved performance (`205bfbf`).
- Introduced EntityCache enhancements with Effect TS integration (`62b1054`).
- Updated error handling to use Effect's Data.TaggedError pattern (`3e4739b`).

### Documentation

- Revamped documentation structure with clearer navigation and organization (`0300116`).
- Enhanced Request and Offer system documentation with detailed field specifications (`9a6700e`).
- Updated documentation for Effect TS patterns and Event Bus integration (`1daab0b`).
- Updated coding standards for Effect TS and Svelte 5 (`52c30eb`).

### Testing

- Enhanced testing guidelines and introduced new Vitest configurations (`9c62f29`).
- Added comprehensive test mocks for Offers and Requests stores (`4168788`).

### Fixed

- Updated `network_seed` in `dna.yaml` to `requests_and_offers_alpha` for consistency (`608a2a8`).
- Fixed RequestForm to properly handle requirements and links arrays (`7994bfb`).

## [0.1.0-alpha.1] - 2025-04-14

### Added

- Initial implementation of core zomes for the Holochain backend.
- Basic SvelteKit frontend structure with TailwindCSS.
- Basic User Management: Create and view basic user profiles.
- Simple Request System: Create and view basic requests.
- Basic Offer System: Create and view basic offers.
- Initial Admin Panel: Basic administrative interface.
- Multiple distribution formats: `.deb`, `.AppImage`, `.exe`, `.webhapp`.

### Changed

- This is the first alpha release with basic functionality. Many features are under development.
- Connectivity between users is currently only possible through the Holochain Launcher.

### Known Issues

- Minor UI Bug: Homepage displays a "404 Not Found" error on initial load (cosmetic).

[0.1.0-beta.2]: https://github.com/happenings-community/requests-and-offers/compare/v0.1.0-alpha.1...v0.1.0-beta.2
[0.1.0-alpha.1]: https://github.com/happenings-community/requests-and-offers/releases/tag/v0.1.0-alpha.1
