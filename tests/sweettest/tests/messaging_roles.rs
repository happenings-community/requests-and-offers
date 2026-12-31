//! Role messages and cases: the admin role, end to end.
//!
//! A message to a role reaches every holder of it; holders claim, note, hand over and
//! close a case together; and the case's state is a fold over its events rather than
//! anything stored. That last point is what replaced #301's private `ReportResolution`,
//! so these cases are the evidence that nothing needs a second writer.
//!
//! Two things are deliberately proven by *absence*: a role message never appears in
//! anyone's `get_inbox`, and a role message whose author has lost the role disappears from
//! every reader. The second is the whole security claim behind role labels, so it is
//! tested by removing an administrator rather than by reasoning about it.
//!
//! Most cases here need three conductors, for two administrators and a member. Each
//! conductor's first zome call costs about twenty seconds, and the test-run rules record
//! that a three-conductor case on the server loses runs to app-install and database
//! timeouts. Claims are therefore combined per case rather than split one per assertion:
//! splitting them would multiply the startup cost without adding a fact. One case per
//! process.

use holochain::prelude::*;
use holochain::sweettest::*;
use requests_and_offers_sweettest::common::*;
use serde::{Deserialize, Serialize};

// -- mirrors of the coordinator's types --

/// Mirror of the coordinator's `RoleRef`.
///
/// Internally tagged, so `Admin` is `{"type": "admin"}` on the wire. The other two
/// variants are here to be refused, which is a fact worth testing: they are shaped now so
/// that briefs C and D add stewards and organisation coordinators without touching the
/// message body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum RoleRef {
    Admin,
    Permission { name: String },
    OrgCoordinator { organization: ActionHash },
}

/// Mirror of the coordinator's `CaseKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum CaseKind {
    TechnicalReport,
}

/// Mirror of the coordinator's `CaseOutcome`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum CaseOutcome {
    Resolved,
    Dismissed,
}

/// Mirror of the coordinator's `CaseEvent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum CaseEvent {
    Claim,
    Release,
    HandOverOffer { to: ActionHash },
    HandOverAccept,
    CaseNote,
    Complete { outcome: CaseOutcome },
    Reopen,
}

/// Mirror of the coordinator's `CaseRef`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaseRef {
    case_id: String,
    opener: ActionHash,
    kind: CaseKind,
    #[serde(default)]
    event: Option<CaseEvent>,
}

/// Mirror of the coordinator's `SendRoleMessageInput`.
///
/// Serialised with a fresh send id, as a personal message is: the coordinator refuses a
/// send without one. A case that is about the id sets `sendId` on the JSON itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SendRoleMessageInput {
    role: RoleRef,
    content: String,
    #[serde(serialize_with = "a_fresh_send_id")]
    send_id: (),
    case_id: String,
    kind: CaseKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    opener: Option<ActionHash>,
    #[serde(skip_serializing_if = "Option::is_none")]
    event: Option<CaseEvent>,
}

/// Mirror of the coordinator's `SendMessageInput`, for the one personal message here.
#[derive(Debug, Clone)]
struct SendMessageInput {
    to_user: ActionHash,
    content: String,
}

impl serde::Serialize for SendMessageInput {
    /// With a fresh send id: the coordinator refuses a send without one, and no case here
    /// is about it.
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut out = serializer.serialize_struct("SendMessageInput", 3)?;
        out.serialize_field("toUser", &self.to_user)?;
        out.serialize_field("content", &self.content)?;
        out.serialize_field("sendId", &fresh_send_id())?;
        out.end()
    }
}

fn a_fresh_send_id<S: serde::Serializer>(_: &(), serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&fresh_send_id())
}

/// Mirror of the coordinator's `SentMessage`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SentMessage {
    #[allow(dead_code)]
    agent: AgentPubKey,
    #[allow(dead_code)]
    hash: ActionHash,
}

/// Mirror of the coordinator's read model.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    #[allow(dead_code)]
    hash: ActionHash,
    from: AgentPubKey,
    #[allow(dead_code)]
    to: AgentPubKey,
    #[allow(dead_code)]
    at: Timestamp,
    content: String,
    #[serde(default)]
    role: Option<RoleRef>,
    #[serde(default)]
    case: Option<CaseRef>,
}

/// Mirror of the coordinator's `MessageRead`, the answer `get_message` gives.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
enum MessageRead {
    NotFound,
    Withheld,
    Unreadable,
    Read(Message),
}

/// Mirror of the coordinator's `InboxEntry`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
enum InboxEntry {
    Read(Message),
    Unreadable {
        hash: ActionHash,
        from: AgentPubKey,
        at: Timestamp,
    },
}

/// Mirror of the coordinator's `HandOver`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HandOver {
    offered_by: AgentPubKey,
    to: ActionHash,
    #[allow(dead_code)]
    at: Timestamp,
}

/// Mirror of the coordinator's `CaseClosure`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaseClosure {
    outcome: CaseOutcome,
    #[allow(dead_code)]
    at: Timestamp,
}

/// Mirror of the coordinator's `Case`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    case_id: String,
    opener: ActionHash,
    #[allow(dead_code)]
    kind: CaseKind,
    #[allow(dead_code)]
    opened_at: Timestamp,
    messages: Vec<Message>,
    claimed_by: Vec<AgentPubKey>,
    closed: Option<CaseClosure>,
    pending_hand_over: Option<HandOver>,
}

/// Mirror of the coordinator's `RoleCorrespondence`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoleCorrespondence {
    role: RoleRef,
    cases: Vec<Case>,
}

// -- helpers --

/// The readable messages, failing loudly if any entry could not be decrypted.
///
/// Same reasoning as `messaging_inbox.rs`: every `Inbox` link is encrypted to the agent
/// reading it, so an `Unreadable` entry is a fault and no case should pass while holding
/// one.
fn readable(entries: Vec<InboxEntry>) -> Vec<Message> {
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            InboxEntry::Read(message) => out.push(message),
            InboxEntry::Unreadable { hash, from, .. } => panic!(
                "inbox holds an undecryptable message {hash:?} from {from:?}; every inbox \
                 link is encrypted to this agent, so this is a fault"
            ),
        }
    }
    out
}

async fn user_hash_of(conductor: &SweetConductor, cell: &SweetCell) -> ActionHash {
    let links: Vec<Link> = conductor
        .call(
            &cell.zome("users_organizations"),
            "get_agent_user",
            cell.agent_pubkey().clone(),
        )
        .await;
    links[0].target.clone().into_action_hash().unwrap()
}

/// Makes an existing accepted member a second network administrator: an
/// administrator invites them and they accept (ruling 46).
async fn add_network_admin(
    admin: (&SweetConductor, &SweetCell),
    new_admin_user: ActionHash,
    new_admin: (&SweetConductor, &SweetCell),
    peers: &[&SweetCell],
) {
    invite_administrator(admin, &new_admin_user, new_admin, peers).await;
}

/// Alice as progenitor and administrator, Bob promoted to a second administrator, Carol
/// an ordinary accepted member.
///
/// Two administrators rather than one, because `remove_administrator` refuses to leave an
/// entity with none (`AdministrationError::LastAdmin`), and because a case claimed and
/// handed over between holders needs two holders to be a real test.
async fn two_admins_and_a_member() -> (
    SweetConductorBatch,
    SweetCell,
    SweetCell,
    SweetCell,
    ActionHash,
    ActionHash,
    ActionHash,
) {
    let (conductors, alice, bob, carol) = setup_three_agents_with_alice_as_progenitor().await;

    for (i, cell, name) in [
        (0usize, &alice, "Alice"),
        (1, &bob, "Bob"),
        (2, &carol, "Carol"),
    ] {
        conductors[i]
            .call::<_, Record>(
                &cell.zome("users_organizations"),
                "create_user",
                sample_user(name),
            )
            .await;
    }
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let alice_user = user_hash_of(&conductors[0], &alice).await;
    let bob_user = user_hash_of(&conductors[1], &bob).await;
    let carol_user = user_hash_of(&conductors[2], &carol).await;

    for user in [&bob_user, &carol_user] {
        accept_entity(&conductors[0], &alice, ENTITY_USERS, user.clone()).await;
    }
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    add_network_admin(
        (&conductors[0], &alice),
        bob_user.clone(),
        (&conductors[1], &bob),
        &[&alice, &bob, &carol],
    )
    .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    (
        conductors, alice, bob, carol, alice_user, bob_user, carol_user,
    )
}

/// Open a case, or add to one, as the caller's own.
fn open_case(case_id: &str, content: &str) -> SendRoleMessageInput {
    SendRoleMessageInput {
        role: RoleRef::Admin,
        content: content.to_string(),
        send_id: (),
        case_id: case_id.to_string(),
        kind: CaseKind::TechnicalReport,
        opener: None,
        event: None,
    }
}

/// Act on somebody else's case, as a holder.
fn on_case(
    case_id: &str,
    opener: &ActionHash,
    content: &str,
    event: Option<CaseEvent>,
) -> SendRoleMessageInput {
    SendRoleMessageInput {
        role: RoleRef::Admin,
        content: content.to_string(),
        send_id: (),
        case_id: case_id.to_string(),
        kind: CaseKind::TechnicalReport,
        opener: Some(opener.clone()),
        event,
    }
}

async fn role_inbox(conductor: &SweetConductor, cell: &SweetCell) -> Vec<Case> {
    conductor
        .call(&cell.zome("messaging"), "get_role_inbox", RoleRef::Admin)
        .await
}

async fn inbox(conductor: &SweetConductor, cell: &SweetCell) -> Vec<Message> {
    let entries: Vec<InboxEntry> = conductor
        .call(&cell.zome("messaging"), "get_inbox", ())
        .await;
    readable(entries)
}

// -- the cases --

/// A case reaches every holder, the reply comes back, and neither shows
/// up in a personal inbox.
///
/// Five claims in one case because they are one journey, and the journey is the fact:
/// Carol's report reaches both administrators and no personal inbox, Alice's reply reaches
/// the other administrator and Carol, and Carol sees the whole thing in her own area. Run
/// separately they would pay four more conductor startups to say the same thing.
#[tokio::test(flavor = "multi_thread")]
async fn a_case_reaches_every_holder_and_the_reply_comes_back() {
    let (conductors, alice, bob, carol, _alice_user, _bob_user, carol_user) =
        two_admins_and_a_member().await;

    // The count before, so the count after means something.
    assert!(
        role_inbox(&conductors[0], &alice).await.is_empty(),
        "Alice's role inbox should be empty before anything is sent"
    );

    // A send id over the bound is refused here as it is on a personal message, before
    // anything is written. (Remove the bound from `require_send_id` and this
    // send goes through.)
    let mut over_long = serde_json::to_value(open_case("case-0", "an id too long to carry")).unwrap();
    over_long["sendId"] = serde_json::Value::String("x".repeat(65));
    match conductors[2]
        .call_fallible::<_, Vec<SentMessage>>(&carol.zome("messaging"), "send_role_message", over_long)
        .await
    {
        Ok(sent) => panic!("a 65 byte send id should be refused, but the send returned {sent:?}"),
        Err(e) => {
            let text = format!("{e} | {e:?}");
            assert!(
                text.contains("over the 64 byte limit"),
                "a 65 byte send id should be refused for its length; got {text}"
            );
        }
    }

    // And a role send with no id is refused, as a personal one is. (Remove the empty
    // check from `require_send_id` and this send goes through.)
    let mut no_id = serde_json::to_value(open_case("case-0", "no id on this one")).unwrap();
    no_id.as_object_mut().unwrap().remove("sendId");
    match conductors[2]
        .call_fallible::<_, Vec<SentMessage>>(&carol.zome("messaging"), "send_role_message", no_id)
        .await
    {
        Ok(sent) => panic!("a role send with no send id should be refused, but it returned {sent:?}"),
        Err(e) => {
            let text = format!("{e} | {e:?}");
            assert!(
                text.contains("A send needs a send ID"),
                "a role send with no send id should be refused for that; got {text}"
            );
        }
    }

    // The real one carries a send id, as a personal message does: it rides in the body,
    // and `find_sent` finds a role send by it. (Drop `send_id` from the body in
    // `send_role_message` and the lookup below finds nothing.)
    let before_sending = Timestamp::now();
    let mut opening = serde_json::to_value(open_case("case-1", "the kettle will not boil")).unwrap();
    opening["sendId"] = serde_json::Value::String("role-send-1".to_string());
    let sent: Vec<SentMessage> = conductors[2]
        .call(&carol.zome("messaging"), "send_role_message", opening)
        .await;
    let found: Option<ActionHash> = conductors[2]
        .call(
            &carol.zome("messaging"),
            "find_sent",
            serde_json::json!({ "sendId": "role-send-1", "since": before_sending }),
        )
        .await;
    assert!(
        found.is_some(),
        "a role message sent with an id should be found by it on the sender's chain"
    );
    assert_eq!(
        sent.len(),
        3,
        "one copy per recipient agent: both administrators and Carol's own copy; got {sent:?}"
    );
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    for (i, cell, who) in [(0usize, &alice, "Alice"), (1, &bob, "Bob")] {
        let cases = role_inbox(&conductors[i], cell).await;
        assert_eq!(
            cases.len(),
            1,
            "{who} should see exactly one case; got {cases:?}"
        );
        assert_eq!(cases[0].case_id, "case-1");
        assert_eq!(
            cases[0].opener, carol_user,
            "the case is keyed by its opener, who is Carol"
        );
        assert_eq!(cases[0].messages.len(), 1, "one message on the case so far");
        assert_eq!(cases[0].messages[0].content, "the kettle will not boil");
        assert!(
            cases[0].closed.is_none() && cases[0].claimed_by.is_empty(),
            "a freshly opened case is open and unclaimed"
        );
        assert!(
            inbox(&conductors[i], cell).await.is_empty(),
            "{who}'s personal inbox should hold no role message"
        );
    }

    assert!(
        inbox(&conductors[2], &carol).await.is_empty(),
        "Carol's own copy of her report is a role message and stays out of her personal inbox"
    );

    // Alice replies as an administrator, on Carol's case.
    conductors[0]
        .call::<_, Vec<SentMessage>>(
            &alice.zome("messaging"),
            "send_role_message",
            on_case("case-1", &carol_user, "which kettle, and what does it do?", None),
        )
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let bobs = role_inbox(&conductors[1], &bob).await;
    assert_eq!(bobs.len(), 1, "still one case, now with a reply on it");
    assert_eq!(
        bobs[0].messages.len(),
        2,
        "the other administrator sees the reply too; got {:?}",
        bobs[0].messages
    );

    let mine: Vec<RoleCorrespondence> = conductors[2]
        .call(&carol.zome("messaging"), "get_my_role_correspondence", ())
        .await;
    assert_eq!(mine.len(), 1, "one role, Admin; got {mine:?}");
    assert_eq!(mine[0].role, RoleRef::Admin);
    assert_eq!(mine[0].cases.len(), 1, "Carol's one case");
    assert_eq!(
        mine[0].cases[0].messages.len(),
        2,
        "Carol sees her report and the reply to it"
    );
    assert!(
        mine[0].cases[0]
            .messages
            .iter()
            .any(|m| &m.from == alice.agent_pubkey()),
        "the reply from the administrator should be in the member's own area"
    );
}

/// You must be accepted to send, not to receive, on the role path too: a holder may
/// reply to a member who opened a case and has since stopped being accepted, and a
/// member who is not a holder may not.
///
/// Carol opens a case while accepted and is then rejected. Bob, accepted but not an
/// administrator, cannot reply on her case: `send_role_message` refuses him as a
/// non-holder before anything is delivered, so this half proves the path and not the
/// gate in `deliver`. Alice, the administrator, can, and Carol reads the reply, which
/// is the point of letting her receive it, and not her own opener (R129). The gate's own
/// refusal is covered on the personal path, in `messaging_inbox`.
#[tokio::test(flavor = "multi_thread")]
async fn a_holder_may_reply_to_an_opener_who_is_no_longer_accepted() {
    let (conductors, alice, bob, carol) = setup_three_agents_with_alice_as_progenitor().await;

    for (i, cell, name) in [
        (0usize, &alice, "Alice"),
        (1, &bob, "Bob"),
        (2, &carol, "Carol"),
    ] {
        conductors[i]
            .call::<_, Record>(
                &cell.zome("users_organizations"),
                "create_user",
                sample_user(name),
            )
            .await;
    }
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    // All three accepted; Alice is the progenitor, so `create_user` made her the
    // network administrator, and Bob is an ordinary member.
    let bob_user = user_hash_of(&conductors[1], &bob).await;
    let carol_user = user_hash_of(&conductors[2], &carol).await;
    for user in [&bob_user, &carol_user] {
        accept_entity(&conductors[0], &alice, ENTITY_USERS, user.clone()).await;
    }
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    // Carol opens a case while she is accepted.
    conductors[2]
        .call::<_, Vec<SentMessage>>(
            &carol.zome("messaging"),
            "send_role_message",
            open_case("case-1", "my application says the wrong town"),
        )
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    // Then she stops being accepted.
    reject_entity(
        &conductors[0],
        &alice,
        ENTITY_USERS,
        carol_user.clone(),
        "wrong town",
    )
    .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    // Bob is accepted but holds no role: refused, as a non-holder.
    let refused = conductors[1]
        .call_fallible::<_, Vec<SentMessage>>(
            &bob.zome("messaging"),
            "send_role_message",
            on_case("case-1", &carol_user, "I can fix that", None),
        )
        .await;
    let err = match refused {
        Err(e) => format!("{e:?}"),
        Ok(sent) => panic!(
            "a member who holds no role should not reach a case opener who is not accepted, \
             but the send returned {sent:?}"
        ),
    };
    assert!(
        err.contains("reply on another member's case as that role"),
        "the refusal should say Bob is not a holder; got {err}"
    );

    // Alice, the administrator, replies, and the reply reaches Carol.
    let sent: Vec<SentMessage> = conductors[0]
        .call(
            &alice.zome("messaging"),
            "send_role_message",
            on_case("case-1", &carol_user, "which town should it say?", None),
        )
        .await;
    assert_eq!(
        sent.len(),
        2,
        "one copy for Alice's own agent and one for Carol's; got {sent:?}"
    );
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    // Carol reads the reply and not her own opener (R129): while a member is not
    // accepted they see only what administrators send them, their own earlier messages
    // included, so the read side drops every message whose author is not accepted *now*,
    // and that is her. Both halves are asserted.
    let mine: Vec<RoleCorrespondence> = conductors[2]
        .call(&carol.zome("messaging"), "get_my_role_correspondence", ())
        .await;
    assert_eq!(mine.len(), 1, "one role, Admin; got {mine:?}");
    assert_eq!(mine[0].cases.len(), 1, "Carol's one case");
    let reply = mine[0]
        .cases[0]
        .messages
        .iter()
        .find(|m| &m.from == alice.agent_pubkey())
        .unwrap_or_else(|| {
            panic!(
                "Carol, no longer accepted, should still read the administrator's reply on \
                 her case; got {:?}",
                mine[0].cases[0].messages
            )
        });
    assert_eq!(reply.content, "which town should it say?");
    assert!(
        mine[0]
            .cases[0]
            .messages
            .iter()
            .all(|m| &m.from != carol.agent_pubkey()),
        "Carol, no longer accepted, should not read her own opener (R129); got {:?}",
        mine[0].cases[0].messages
    );
}

/// Claiming, completing, reopening and handing over, as one fold.
///
/// One case rather than three, because each of these is a step in the same event log and
/// the state after every step is what is being checked. The order matters: both claims
/// stand, then a completion closes, then a reopen opens, then a hand-over moves the claim.
#[tokio::test(flavor = "multi_thread")]
async fn claiming_completing_reopening_and_handing_over() {
    let (conductors, alice, bob, carol, _alice_user, bob_user, carol_user) =
        two_admins_and_a_member().await;

    conductors[2]
        .call::<_, Vec<SentMessage>>(
            &carol.zome("messaging"),
            "send_role_message",
            open_case("case-2", "the app will not open my messages"),
        )
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    // Both administrators claim, and both claims stand. Claims inform, never block.
    for (i, cell) in [(0usize, &alice), (1, &bob)] {
        conductors[i]
            .call::<_, Vec<SentMessage>>(
                &cell.zome("messaging"),
                "send_role_message",
                on_case(
                    "case-2",
                    &carol_user,
                    "I am looking at this",
                    Some(CaseEvent::Claim),
                ),
            )
            .await;
    }
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let cases = role_inbox(&conductors[0], &alice).await;
    assert_eq!(cases.len(), 1);
    assert_eq!(
        cases[0].claimed_by.len(),
        2,
        "both claims should stand; a claim informs and never blocks. got {:?}",
        cases[0].claimed_by
    );
    assert!(
        cases[0].claimed_by.contains(alice.agent_pubkey())
            && cases[0].claimed_by.contains(bob.agent_pubkey()),
        "both administrators should appear as claimants"
    );

    // Complete, then reopen. Both notes survive, in order.
    conductors[0]
        .call::<_, Vec<SentMessage>>(
            &alice.zome("messaging"),
            "send_role_message",
            on_case(
                "case-2",
                &carol_user,
                "fixed in the next build",
                Some(CaseEvent::Complete {
                    outcome: CaseOutcome::Resolved,
                }),
            ),
        )
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let cases = role_inbox(&conductors[1], &bob).await;
    let closed = cases[0]
        .closed
        .as_ref()
        .expect("the case should be closed after Complete");
    assert_eq!(closed.outcome, CaseOutcome::Resolved);

    conductors[1]
        .call::<_, Vec<SentMessage>>(
            &bob.zome("messaging"),
            "send_role_message",
            on_case(
                "case-2",
                &carol_user,
                "it is back, reopening",
                Some(CaseEvent::Reopen),
            ),
        )
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let cases = role_inbox(&conductors[0], &alice).await;
    assert!(
        cases[0].closed.is_none(),
        "Reopen should clear the closure; got {:?}",
        cases[0].closed
    );
    let notes: Vec<&str> = cases[0]
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect();
    let completed_at = notes
        .iter()
        .position(|c| *c == "fixed in the next build")
        .expect("the completion note should be on the case");
    let reopened_at = notes
        .iter()
        .position(|c| *c == "it is back, reopening")
        .expect("the reopening note should be on the case");
    assert!(
        completed_at < reopened_at,
        "both notes should be present in the order they happened; got {notes:?}"
    );

    // Alice offers the case to Bob, Bob accepts, and the claim moves.
    conductors[0]
        .call::<_, Vec<SentMessage>>(
            &alice.zome("messaging"),
            "send_role_message",
            on_case(
                "case-2",
                &carol_user,
                "over to you",
                Some(CaseEvent::HandOverOffer {
                    to: bob_user.clone(),
                }),
            ),
        )
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let cases = role_inbox(&conductors[1], &bob).await;
    let pending = cases[0]
        .pending_hand_over
        .as_ref()
        .expect("the offer should be pending before it is accepted");
    assert_eq!(&pending.offered_by, alice.agent_pubkey());
    assert_eq!(pending.to, bob_user);

    // Release Bob's own earlier claim first, so that "the claim moved" is visible rather
    // than hidden behind a claim he already had.
    conductors[1]
        .call::<_, Vec<SentMessage>>(
            &bob.zome("messaging"),
            "send_role_message",
            on_case(
                "case-2",
                &carol_user,
                "standing back for now",
                Some(CaseEvent::Release),
            ),
        )
        .await;
    conductors[1]
        .call::<_, Vec<SentMessage>>(
            &bob.zome("messaging"),
            "send_role_message",
            on_case("case-2", &carol_user, "taking it", Some(CaseEvent::HandOverAccept)),
        )
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let cases = role_inbox(&conductors[0], &alice).await;
    assert!(
        cases[0].pending_hand_over.is_none(),
        "an accepted offer is no longer pending"
    );
    assert!(
        cases[0].claimed_by.contains(bob.agent_pubkey()),
        "the accepting administrator should hold the claim; got {:?}",
        cases[0].claimed_by
    );
    assert!(
        !cases[0].claimed_by.contains(alice.agent_pubkey()),
        "the offering administrator's claim should have moved away; got {:?}",
        cases[0].claimed_by
    );
}

/// the one that breaks on purpose: a removed administrator's role messages are
/// withheld from every reader.
///
/// This is the whole security claim behind role labels. The label inside the ciphertext is a
/// claim, and each reader tests it against the DHT when it reads. Bob replies as an
/// administrator, is then removed, and his reply disappears from Alice's view of the case,
/// from Carol's own area, and from `get_message`, the path a nudge takes, without anything
/// being deleted or rewritten.
///
/// **How to make this go red:** in
/// `coordinator/messaging/src/inbox.rs`, make `claims_the_role` return `false`, so no
/// message is read as claiming the role and `holds_role` is never asked. Bob's reply then
/// survives his removal, both counts below are one too high, and `get_message` reads it.
/// Or drop the `role_claim_stands` check from `get_message` alone: only the last assertion
/// fails.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_admins_role_messages_are_withheld() {
    let (conductors, alice, bob, carol, _alice_user, bob_user, carol_user) =
        two_admins_and_a_member().await;

    conductors[2]
        .call::<_, Vec<SentMessage>>(
            &carol.zome("messaging"),
            "send_role_message",
            open_case("case-3", "my profile picture will not upload"),
        )
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let bob_reply: Vec<SentMessage> = conductors[1]
        .call(
            &bob.zome("messaging"),
            "send_role_message",
            on_case("case-3", &carol_user, "what format is the file?", None),
        )
        .await;
    // Alice's own copy, the one a nudge to her would carry.
    let reply_to_alice = bob_reply
        .iter()
        .find(|sent| sent.agent == *alice.agent_pubkey())
        .expect("Bob's reply should have a copy for Alice, a holder")
        .hash
        .clone();
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let read_before: MessageRead = conductors[0]
        .call(&alice.zome("messaging"), "get_message", reply_to_alice.clone())
        .await;
    assert!(
        matches!(read_before, MessageRead::Read(_)),
        "while Bob is an administrator get_message reads his reply; got {read_before:?}"
    );

    let before = role_inbox(&conductors[0], &alice).await;
    assert_eq!(
        before[0].messages.len(),
        2,
        "while Bob is an administrator his reply is part of the case; got {:?}",
        before[0].messages
    );

    let removed: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "remove_administrator",
            EntityActionHashAgents {
                entity: ENTITY_NETWORK.to_string(),
                entity_original_action_hash: bob_user.clone(),
                agent_pubkeys: vec![bob.agent_pubkey().clone()],
            },
        )
        .await;
    assert!(removed, "Bob should have been removed as an administrator");
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let after = role_inbox(&conductors[0], &alice).await;
    assert_eq!(
        after[0].messages.len(),
        1,
        "Bob's reply claimed a role he no longer holds and should be withheld on read; \
         got {:?}",
        after[0].messages
    );
    assert_eq!(
        after[0].messages[0].from,
        *carol.agent_pubkey(),
        "the message that survives is Carol's, who never claimed a role"
    );

    let mine: Vec<RoleCorrespondence> = conductors[2]
        .call(&carol.zome("messaging"), "get_my_role_correspondence", ())
        .await;
    assert_eq!(
        mine[0].cases[0].messages.len(),
        1,
        "the member's own area applies the same check; got {:?}",
        mine[0].cases[0].messages
    );

    let read_after: MessageRead = conductors[0]
        .call(&alice.zome("messaging"), "get_message", reply_to_alice)
        .await;
    assert!(
        matches!(read_after, MessageRead::Withheld),
        "get_message, the nudge path, applies the same role check; got {read_after:?}"
    );
}

/// Two members who pick the same `case_id` get two cases, not one.
///
/// A case is keyed by the opener's `User` *and* the ID, because the sender chooses the ID.
/// Bob is an administrator here, so he is the reader; Carol and Alice are the two openers.
/// Alice is also an administrator, which does not matter: what is being tested is the key.
#[tokio::test(flavor = "multi_thread")]
async fn a_reused_case_id_from_another_member_opens_a_separate_case() {
    let (conductors, alice, bob, carol, alice_user, _bob_user, carol_user) =
        two_admins_and_a_member().await;

    for (i, cell, what) in [
        (2usize, &carol, "Carol cannot log in"),
        (0, &alice, "Alice cannot log in either"),
    ] {
        conductors[i]
            .call::<_, Vec<SentMessage>>(
                &cell.zome("messaging"),
                "send_role_message",
                open_case("shared-id", what),
            )
            .await;
    }
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let cases = role_inbox(&conductors[1], &bob).await;
    assert_eq!(
        cases.len(),
        2,
        "the same case_id from two openers is two cases; got {cases:?}"
    );
    assert!(
        cases.iter().all(|c| c.case_id == "shared-id"),
        "both carry the ID that was reused"
    );
    let openers: Vec<&ActionHash> = cases.iter().map(|c| &c.opener).collect();
    assert!(
        openers.contains(&&carol_user) && openers.contains(&&alice_user),
        "the two cases should be distinguished by their openers; got {openers:?}"
    );
    assert!(
        cases.iter().all(|c| c.messages.len() == 1),
        "neither case should have collected the other's message; got {cases:?}"
    );
}

/// The refusals, with their reasons.
///
/// Two conductors rather than three: a non-holder and one administrator is all these need,
/// and the test-run rules are clear about what a third conductor costs. Alice is the
/// progenitor and so an administrator; Bob is an ordinary accepted member.
#[tokio::test(flavor = "multi_thread")]
async fn the_role_calls_refuse_a_non_holder_and_the_roles_that_are_not_built_yet() {
    let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

    for (i, cell, name) in [(0usize, &alice, "Alice"), (1, &bob, "Bob")] {
        conductors[i]
            .call::<_, Record>(
                &cell.zome("users_organizations"),
                "create_user",
                sample_user(name),
            )
            .await;
    }
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let alice_user = user_hash_of(&conductors[0], &alice).await;
    let bob_user = user_hash_of(&conductors[1], &bob).await;
    for user in [&bob_user] {
        accept_entity(&conductors[0], &alice, ENTITY_USERS, user.clone()).await;
    }
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob opens a case legitimately: writing *to* a role claims nothing.
    conductors[1]
        .call::<_, Vec<SentMessage>>(
            &bob.zome("messaging"),
            "send_role_message",
            open_case("case-4", "the search box does nothing"),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // A non-administrator cannot read the role inbox.
    let err = conductors[1]
        .call_fallible::<_, Vec<Case>>(&bob.zome("messaging"), "get_role_inbox", RoleRef::Admin)
        .await
        .expect_err("a non-administrator should not be able to read the admin role inbox")
        .to_string();
    assert!(
        err.contains("holder of that role") && err.contains("read that role's inbox"),
        "the refusal should name the role and what was attempted; got {err}"
    );

    // A non-administrator cannot send a case event, even on their own case.
    let err = conductors[1]
        .call_fallible::<_, Vec<SentMessage>>(
            &bob.zome("messaging"),
            "send_role_message",
            SendRoleMessageInput {
                event: Some(CaseEvent::Claim),
                ..open_case("case-4", "I will handle my own report")
            },
        )
        .await
        .expect_err("a non-administrator should not be able to send a case event")
        .to_string();
    assert!(
        err.contains("send a case event"),
        "the refusal should say what was attempted; got {err}"
    );

    // Nor reply as the role on somebody else's case.
    let err = conductors[1]
        .call_fallible::<_, Vec<SentMessage>>(
            &bob.zome("messaging"),
            "send_role_message",
            on_case("case-5", &alice_user, "speaking for the admins", None),
        )
        .await
        .expect_err("a non-administrator should not be able to reply as the role")
        .to_string();
    assert!(
        err.contains("reply on another member's case as that role"),
        "the refusal should say what was attempted; got {err}"
    );

    // The two roles not switched on yet, refused with a reason that says so.
    for role in [
        RoleRef::Permission {
            name: "steward".to_string(),
        },
        RoleRef::OrgCoordinator {
            organization: alice_user.clone(),
        },
    ] {
        let err = conductors[0]
            .call_fallible::<_, Vec<SentMessage>>(
                &alice.zome("messaging"),
                "send_role_message",
                SendRoleMessageInput {
                    role: role.clone(),
                    ..open_case("case-6", "anyone there?")
                },
            )
            .await
            .expect_err("a role that is not enabled yet should be refused")
            .to_string();
        assert!(
            err.contains("not enabled yet"),
            "the refusal for {role:?} should say the role is not enabled yet; got {err}"
        );
    }

    // And an administrator reading their own role inbox still works, so the refusals above
    // are about the role and not about the call being broken.
    let cases = role_inbox(&conductors[0], &alice).await;
    assert_eq!(
        cases.len(),
        1,
        "the administrator should see Bob's case; got {cases:?}"
    );

    // A personal message in the same network still behaves: it reaches the inbox and
    // carries no role.
    conductors[0]
        .call::<_, Vec<SentMessage>>(
            &alice.zome("messaging"),
            "send_message",
            SendMessageInput {
                to_user: bob_user.clone(),
                content: "looking at your report now".to_string(),
            },
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let bobs = inbox(&conductors[1], &bob).await;
    assert_eq!(bobs.len(), 1, "the personal message should arrive; got {bobs:?}");
    assert!(
        bobs[0].role.is_none(),
        "a personal message carries no role, which is what keeps it in get_inbox"
    );
}

/// What the caller already holds, as the interface passes it to `get_inbox_delta`.
#[derive(Serialize, Deserialize, Debug)]
struct GetInboxDeltaInput {
    known: Vec<ActionHash>,
    skipped: Vec<ActionHash>,
}

/// What `get_inbox_delta` returns, as the interface reads it.
#[derive(Serialize, Deserialize, Debug)]
struct InboxDelta {
    visible: Vec<ActionHash>,
    entries: Vec<InboxEntry>,
    skipped: Vec<ActionHash>,
}

/// A role message is never personal chat for a reader that polls, and is fetched once.
///
/// Alice, an administrator, holds one role message (Carol's case) and one personal
/// message (from Carol) in the same inbox. Three reads. Knowing nothing, she is sent
/// the personal message only, and the role message comes back by hash in `skipped`.
/// Passing both back, she is sent nothing and each hash stays in its own list. Passing
/// back only the personal one, the role message is still `skipped` and still never an
/// entry: forgetting the list costs a fetch, never a leak into chat.
///
/// **To make this go red:** push a role message into `entries` in `get_inbox_delta`
/// (the first read then returns two entries), or list every hash that passes the link
/// filters as `visible` (the role hash then shows in `visible`), or drop
/// `already_skipped` from the split (the second read then loses the role hash from
/// `skipped`, because nothing fetched it to find out what it is).
#[tokio::test(flavor = "multi_thread")]
async fn a_polling_reader_is_told_which_messages_are_role_messages() {
    let (conductors, alice, bob, carol, alice_user, _bob_user, _carol_user) =
        two_admins_and_a_member().await;

    let _: Vec<SentMessage> = conductors[2]
        .call(
            &carol.zome("messaging"),
            "send_role_message",
            open_case("case-delta", "the kettle will not boil"),
        )
        .await;
    let personal: Vec<SentMessage> = conductors[2]
        .call(
            &carol.zome("messaging"),
            "send_message",
            SendMessageInput {
                to_user: alice_user,
                content: "and thank you for looking".to_string(),
            },
        )
        .await;
    assert_eq!(personal.len(), 1, "Alice has one agent; got {personal:?}");
    let personal_hash = personal[0].hash.clone();
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let delta = |known: Vec<ActionHash>, skipped: Vec<ActionHash>| {
        let conductor = &conductors[0];
        let zome = alice.zome("messaging");
        async move {
            let out: InboxDelta = conductor
                .call(&zome, "get_inbox_delta", GetInboxDeltaInput { known, skipped })
                .await;
            out
        }
    };

    let first = delta(vec![], vec![]).await;
    assert_eq!(
        first.entries.len(),
        1,
        "knowing nothing, Alice is sent the personal message and not the role message; got {:?}",
        first.entries
    );
    assert_eq!(
        first.visible,
        vec![personal_hash.clone()],
        "only the personal message is visible as chat"
    );
    assert_eq!(
        first.skipped.len(),
        1,
        "the role message comes back by hash, to be passed back; got {:?}",
        first.skipped
    );
    let role_hash = first.skipped[0].clone();
    assert_ne!(role_hash, personal_hash, "the two lists name different messages");

    let second = delta(vec![personal_hash.clone()], vec![role_hash.clone()]).await;
    assert!(
        second.entries.is_empty(),
        "holding both, Alice is sent nothing; got {:?}",
        second.entries
    );
    assert_eq!(second.visible, vec![personal_hash.clone()]);
    assert_eq!(
        second.skipped,
        vec![role_hash.clone()],
        "a role message passed back stays a role message, with no fetch to find out"
    );

    let third = delta(vec![personal_hash.clone()], vec![]).await;
    assert!(
        third.entries.is_empty(),
        "a reader that forgot the list is still never sent a role message as chat; got {:?}",
        third.entries
    );
    assert_eq!(third.visible, vec![personal_hash]);
    assert_eq!(third.skipped, vec![role_hash]);
}

/// A case message at the size limit, in the worst characters, with the largest envelope
/// that can be sent today: the `Admin` role, a 64-byte case id, a 64-byte send id, and on
/// the reply an opener's `User` hash and a hand-over offer, the event that carries a hash.
/// It reaches both holders and the reply reaches the opener, each opened through Lair's
/// 8 KiB channel. A named-permission role would add about 75 bytes more; that is in
/// `MAX_CIPHERTEXT_BYTES`'s arithmetic, but no role of that kind can be sent yet.
///
/// This shows the limit holds; it passes on the old 16 KiB zomes too, which would also
/// carry 3 KiB. `a_message_one_byte_over_the_size_limit_is_refused` is the one that goes
/// red on them.
#[tokio::test(flavor = "multi_thread")]
async fn a_case_message_at_the_size_limit_reaches_every_holder_and_back() {
    let (conductors, alice, bob, carol, _alice_user, bob_user, carol_user) =
        two_admins_and_a_member().await;
    // Every byte of `é` is over 0x80, which Lair carries at two bytes each.
    let content = "é".repeat(1536);
    assert_eq!(content.len(), 3 * 1024, "the limit, in bytes");
    let case_id = "c".repeat(64);

    let mut opening = serde_json::to_value(open_case(&case_id, &content)).unwrap();
    opening["sendId"] = serde_json::Value::String("x".repeat(64));
    conductors[2]
        .call::<_, Vec<SentMessage>>(&carol.zome("messaging"), "send_role_message", opening)
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    for (i, cell, who) in [(0usize, &alice, "Alice"), (1, &bob, "Bob")] {
        let cases = role_inbox(&conductors[i], cell).await;
        assert_eq!(cases.len(), 1, "{who} has Carol's case");
        assert_eq!(cases[0].messages[0].content, content, "{who} reads it whole");
    }

    let mut reply = serde_json::to_value(on_case(
        &case_id,
        &carol_user,
        &content,
        Some(CaseEvent::HandOverOffer { to: bob_user }),
    ))
    .unwrap();
    reply["sendId"] = serde_json::Value::String("y".repeat(64));
    conductors[0]
        .call::<_, Vec<SentMessage>>(&alice.zome("messaging"), "send_role_message", reply)
        .await;
    await_consistency_s(15, [&alice, &bob, &carol])
        .await
        .unwrap();

    let mine: Vec<RoleCorrespondence> = conductors[2]
        .call(&carol.zome("messaging"), "get_my_role_correspondence", ())
        .await;
    let messages = &mine[0].cases[0].messages;
    assert_eq!(messages.len(), 2, "Carol has her report and the reply");
    assert!(
        messages
            .iter()
            .all(|m| m.content == content),
        "both read whole; got lengths {:?}",
        messages.iter().map(|m| m.content.len()).collect::<Vec<_>>()
    );
}

// -- who receives a role message: the grants, not the roster --

/// The agent's live network administrator grant, or `None`.
async fn admin_grant_of(
    conductor: &SweetConductor,
    cell: &SweetCell,
    agent: &AgentPubKey,
) -> Option<ActionHash> {
    conductor
        .call(
            &cell.zome("administration"),
            "can",
            serde_json::json!({ "agent": agent, "ability": "Administer", "scope": null }),
        )
        .await
}

/// The agent keys a send wrote a copy for.
fn agents_of(sent: &[SentMessage]) -> Vec<AgentPubKey> {
    sent.iter().map(|copy| copy.agent.clone()).collect()
}

/// An administrator whose grant was revoked past the app is sent no case.
///
/// Mallory, the second administrator, revokes her own admin grant with a modified
/// client. Her roster link stays, as every roster link does (#234), and the roster
/// leaves her out, as it lists only those whose admin grant stands. Who receives a
/// role message is read from the grants, as `holds_role` reads who may act as one, so
/// Carol's report reaches Alice and Carol's own agent, and no copy is sealed to Mallory.
///
/// **To make this go red:** have `role_holders` count a revoked grant
/// as standing: Mallory's agent is back among the copies.
#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_administrator_is_sent_no_case() {
    const ROLE_REVOCATION: u8 = 2; // utils::grants::ROLE_REVOCATION_ENTRY_INDEX
    const GRANT_REVOCATIONS_LINK: u8 = 8; // administration_integrity::LinkTypes
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, carol) = (&cells[0], &cells[1]);
    let everyone = [alice, carol, &mallory];
    for (i, cell, name) in [(0usize, alice, "Alice"), (1, carol, "Carol"), (2, &mallory, "Mallory")] {
        conductors[i]
            .call::<_, Record>(&cell.zome("users_organizations"), "create_user", sample_user(name))
            .await;
    }
    await_consistency_s(15, everyone).await.unwrap();
    let carol_user = user_hash_of(&conductors[1], carol).await;
    let mallory_user = user_hash_of(&conductors[2], &mallory).await;
    for user in [&carol_user, &mallory_user] {
        accept_entity(&conductors[0], alice, ENTITY_USERS, user.clone()).await;
    }
    await_consistency_s(15, everyone).await.unwrap();
    add_network_admin((&conductors[0], alice), mallory_user, (&conductors[2], &mallory), &everyone).await;
    await_consistency_s(15, everyone).await.unwrap();

    let her_grant = admin_grant_of(&conductors[0], alice, mallory.agent_pubkey())
        .await
        .expect("Mallory administers the network before the revocation");
    let administration = zome_index(&conductors[2], &mallory, "administration_integrity").await;
    #[derive(Debug, serde::Serialize, serde::Deserialize)]
    struct ForgedRevocation {
        grant: ActionHash,
        authority: ActionHash,
        reason: String,
    }
    holochain_serialized_bytes::holochain_serial!(ForgedRevocation);
    let revocation = forge_entry(
        &conductors[2],
        &mallory,
        administration,
        ROLE_REVOCATION,
        ForgedRevocation { grant: her_grant.clone(), authority: her_grant.clone(), reason: "past the app".to_string() },
    )
    .await;
    let _: ActionHash = conductors[2]
        .call(
            &mallory.zome("forge"),
            "forge_link",
            serde_json::json!({
                "base": AnyLinkableHash::from(her_grant.clone()),
                "target": AnyLinkableHash::from(revocation),
                "zome_index": administration,
                "link_type": GRANT_REVOCATIONS_LINK,
                "tag": Vec::<u8>::new(),
            }),
        )
        .await;
    await_consistency_s(15, everyone).await.unwrap();
    assert_eq!(
        admin_grant_of(&conductors[1], carol, mallory.agent_pubkey()).await,
        None,
        "Mallory no longer administers, read from Carol's node"
    );
    let roster: Vec<Link> = conductors[1]
        .call(&carol.zome("administration"), "get_all_administrators_links", ENTITY_NETWORK.to_string())
        .await;
    assert_eq!(roster.len(), 1, "the roster leaves her out too: it lists only those whose admin grant stands");

    let sent: Vec<SentMessage> = conductors[1]
        .call(&carol.zome("messaging"), "send_role_message", open_case("after-revocation", "the kettle again"))
        .await;
    let reached = agents_of(&sent);
    assert!(
        reached.contains(alice.agent_pubkey()),
        "Alice still administers, so the case reaches her; copies went to {reached:?}"
    );
    assert!(reached.contains(carol.agent_pubkey()), "the sender keeps her own copy");
    assert!(
        !reached.contains(mallory.agent_pubkey()),
        "no copy is sealed to Mallory, whose grant is revoked; copies went to {reached:?}"
    );
}

/// A member cannot empty the roster, and a case reaches the administrators.
///
/// Mallory, an ordinary member with a modified client, tries to tombstone every
/// `AllAdministrators` link. Each tombstone is refused: the roster is an index whose
/// links stay (#234). Her report reaches Alice, who holds the role, and Alice finds the
/// case in her role inbox.
///
/// Mallory with a modified client.
///
/// **To make this go red:** drop the `RosterTombstoneRefused` arm from the
/// administration integrity zome: her tombstones are written and the roster reads empty.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_cannot_empty_the_roster_and_a_case_reaches_the_administrators() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];

    for (i, cell, name) in [(0usize, alice, "Alice"), (1, &mallory, "Mallory")] {
        conductors[i]
            .call::<_, Record>(
                &cell.zome("users_organizations"),
                "create_user",
                sample_user(name),
            )
            .await;
    }
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    for (i, cell) in [(1usize, &mallory)] {
        let user = user_hash_of(&conductors[i], cell).await;
        accept_entity(&conductors[0], alice, ENTITY_USERS, user).await;
    }
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    assert!(
        admin_grant_of(&conductors[1], &mallory, alice.agent_pubkey())
            .await
            .is_some(),
        "Alice administers the network, read from Mallory's node"
    );

    let roster: Vec<Link> = conductors[1]
        .call(
            &mallory.zome("administration"),
            "get_all_administrators_links",
            ENTITY_NETWORK.to_string(),
        )
        .await;
    assert!(!roster.is_empty(), "Alice is on the roster to begin with");
    for link in &roster {
        let gone = conductors[1]
            .call_fallible::<_, ActionHash>(&mallory.zome("forge"), "forge_delete_link", link.create_link_hash.clone())
            .await;
        assert!(
            gone.as_ref().is_err_and(|e| format!("{e:?}").contains("an administrator roster link is never tombstoned")),
            "Mallory's tombstone on a roster link is refused: {gone:?}"
        );
    }
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    let roster_after: Vec<Link> = conductors[1]
        .call(
            &mallory.zome("administration"),
            "get_all_administrators_links",
            ENTITY_NETWORK.to_string(),
        )
        .await;
    assert_eq!(roster_after.len(), roster.len(), "the roster still lists Alice");

    let sent: Vec<SentMessage> = conductors[1]
        .call(
            &mallory.zome("messaging"),
            "send_role_message",
            open_case("emptied-roster", "is anyone there?"),
        )
        .await;
    let reached = agents_of(&sent);
    assert!(
        reached.contains(alice.agent_pubkey()),
        "the case reaches Alice, who holds the role; copies went to {reached:?}"
    );
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    let cases = role_inbox(&conductors[0], alice).await;
    assert_eq!(
        cases.len(),
        1,
        "Alice finds Mallory's case in her role inbox"
    );
}

// -- the third door: a member put on the roster by a modified client --

/// The index of an integrity zome, read from the DNA, so a forged write lands in the
/// zome it is aimed at.
async fn zome_index(conductor: &SweetConductor, mallory: &SweetCell, name: &str) -> u8 {
    let names: Vec<String> = conductor
        .call(&mallory.zome("forge"), "integrity_zome_names", ())
        .await;
    names
        .iter()
        .position(|n| n == name)
        .unwrap_or_else(|| panic!("{name} is not an integrity zome; got {names:?}")) as u8
}

/// Mallory writes an entry of the given type with the bytes as given.
async fn forge_entry<E: TryInto<SerializedBytes>>(
    conductor: &SweetConductor,
    mallory: &SweetCell,
    zome_index: u8,
    entry_index: u8,
    entry: E,
) -> ActionHash
where
    E::Error: std::fmt::Debug,
{
    let bytes: SerializedBytes = entry.try_into().expect("the entry should serialize");
    conductor
        .call(
            &mallory.zome("forge"),
            "forge_entry",
            serde_json::json!({ "zome_index": zome_index, "entry_index": entry_index, "entry": bytes }),
        )
        .await
}

/// A member put on the roster by a modified client is sent no case.
///
/// A roster link is valid when its tag carries an admin grant its author wrote
/// (`validate_roster_link`); the rule does not look at the target. Mallory, an
/// administrator running the `forge` zome, writes an admin grant of her own and then a
/// roster link with that grant in its tag, from the real roster's base to Bob, an
/// ordinary member who holds no admin grant. Reading holders from the roster, Carol's report
/// then reached Bob: this door leaks a case rather than stopping one. Read from the
/// grants, no copy is sealed to Bob. The roster itself lists only those whose admin
/// grant stands, so it leaves Bob out too.
///
/// **To make this go red:** have `get_all_administrators_links` return every link,
/// unfiltered: the roster lists Bob.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_put_on_the_roster_by_a_modified_client_is_sent_no_case() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(3, true).await;
    let (alice, bob, carol) = (&cells[0], &cells[1], &cells[2]);
    let everyone = [alice, bob, carol, &mallory];

    for (i, (cell, name)) in everyone
        .iter()
        .zip(["Alice", "Bob", "Carol", "Mallory"])
        .enumerate()
    {
        conductors[i]
            .call::<_, Record>(&cell.zome("users_organizations"), "create_user", sample_user(name))
            .await;
    }
    await_consistency_s(15, everyone).await.unwrap();
    let mut users = Vec::new();
    for (i, cell) in everyone.iter().enumerate() {
        users.push(user_hash_of(&conductors[i], cell).await);
    }
    for user in &users[1..] {
        accept_entity(&conductors[0], alice, ENTITY_USERS, user.clone()).await;
    }
    await_consistency_s(15, everyone).await.unwrap();

    // Alice makes Mallory an administrator, so the grant Mallory writes is valid.
    add_network_admin((&conductors[0], alice), users[3].clone(), (&conductors[3], &mallory), &everyone).await;
    await_consistency_s(15, everyone).await.unwrap();
    let hers = admin_grant_of(&conductors[3], &mallory, mallory.agent_pubkey())
        .await
        .expect("Mallory administers the network");

    // Her own admin grant, which she wrote herself on accepting the invitation (ruling 46),
    // is what a roster link's tag must carry.
    let written = hers;

    // The forged roster link: base, zome and type copied from a real roster link, the
    // target Bob's profile, the tag the grant Mallory just wrote.
    let roster: Vec<Link> = conductors[3]
        .call(
            &mallory.zome("administration"),
            "get_all_administrators_links",
            ENTITY_NETWORK.to_string(),
        )
        .await;
    let real = roster.first().expect("the roster lists the administrators");
    let _: ActionHash = conductors[3]
        .call(
            &mallory.zome("forge"),
            "forge_link",
            serde_json::json!({
                "base": real.base,
                "target": AnyLinkableHash::from(users[1].clone()),
                "zome_index": real.zome_index.0,
                "link_type": real.link_type.0,
                "tag": written.get_raw_39().to_vec(),
            }),
        )
        .await;
    await_consistency_s(15, everyone).await.unwrap();

    let listed: Vec<Link> = conductors[2]
        .call(
            &carol.zome("administration"),
            "get_all_administrators_links",
            ENTITY_NETWORK.to_string(),
        )
        .await;
    assert!(
        !listed.iter().any(|link| link.target == users[1].clone().into()),
        "the forged link is valid, and the roster leaves Bob out, read from Carol's node: he holds no admin grant"
    );
    assert_eq!(
        admin_grant_of(&conductors[2], carol, bob.agent_pubkey()).await,
        None,
        "Bob holds no admin grant"
    );

    let sent: Vec<SentMessage> = conductors[2]
        .call(
            &carol.zome("messaging"),
            "send_role_message",
            open_case("forged-roster", "who reads this?"),
        )
        .await;
    let reached = agents_of(&sent);
    assert!(
        reached.contains(alice.agent_pubkey()),
        "the case reaches Alice, who holds the role; copies went to {reached:?}"
    );
    assert!(
        !reached.contains(bob.agent_pubkey()),
        "no copy is sealed to Bob, whom only a forged roster link names; copies went to {reached:?}"
    );
}
