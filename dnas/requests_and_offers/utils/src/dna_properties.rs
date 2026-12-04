use hdk::prelude::*;

use crate::errors::CommonError;

/// `deny_unknown_fields` is load-bearing rather than tidiness.
///
/// Without it, serde treats an absent `progenitor_pubkey` as `None` and silently skips
/// every field it does not recognise, so this struct deserialises successfully from *any*
/// DNA's properties and reports "no progenitor configured". `check_if_progenitor`
/// (`dnas/requests_and_offers/utils/src/lib.rs` line 16) then returns `false` permanently,
/// and the doc comment below invites a reader to treat that as dev mode. Proven by
/// `conversation_properties_are_rejected`.
///
/// The cost is a coupling: any property added to `workdir/happ.yaml` must be added here in
/// the same change, or every progenitor check in the app fails at the first zome call.
/// That is deliberate. A loud failure at deploy time beats silently denying the progenitor
/// their own status, which is the exact shape the membrane work would otherwise introduce
/// when it adds its own properties. Proven by `additional_properties_are_rejected`.
///
/// `workdir/happ.yaml` line 15 is the manifest this must stay in step with.
#[derive(Serialize, Deserialize, SerializedBytes, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct DnaProperties {
  pub progenitor_pubkey: Option<String>,
  /// Spike for #616: the network's founding keys, as `uhCAk...` strings. When set, a
  /// quorum of these keys signs the first admin list, administrators take their seats on
  /// the lists (`Authority::List`), and the single-key root (`Authority::Progenitor`) is
  /// closed.
  #[serde(default)]
  pub founding_keys: Option<Vec<String>>,
  /// How many distinct founding keys must sign an admin list for it to carry their authority.
  #[serde(default)]
  pub founding_quorum: Option<u8>,
}

/// A founding quorum: the network's, read from its properties, or an organisation's, read
/// from its claim (spike for #616).
#[derive(Debug, Clone, PartialEq)]
pub struct FoundingQuorum {
  pub keys: Vec<AgentPubKey>,
  pub quorum: u8,
}

impl FoundingQuorum {
  /// Distinct keys, and a quorum of more than half of them and no more than all: two
  /// disjoint quorums cannot both exist, and one key alone signs only where there is one
  /// key (1 of 1), which is declared. One rule for the network and every organisation.
  pub fn checked(keys: Vec<AgentPubKey>, quorum: u8) -> Result<FoundingQuorum, String> {
    for (i, key) in keys.iter().enumerate() {
      if keys[..i].contains(key) {
        return Err(format!("founding key {key} is listed twice"));
      }
    }
    if quorum == 0 || (quorum as usize) * 2 <= keys.len() || quorum as usize > keys.len() {
      return Err(format!(
        "founding_quorum {quorum} must be more than half of the {} founding keys, and no more than all of them",
        keys.len()
      ));
    }
    Ok(FoundingQuorum { keys, quorum })
  }
}

impl DnaProperties {
  pub fn get() -> ExternResult<Self> {
    dna_info()?
      .modifiers
      .properties
      .try_into()
      .map_err(|err| CommonError::Serialize(err).into())
  }

  /// The founding quorum, or `None` when the network has none. Any half-configured or
  /// weak setting is an error, so nobody can be seated rather than anybody.
  pub fn get_founding_quorum() -> ExternResult<Option<FoundingQuorum>> {
    DnaProperties::get()?
      .founding_quorum()
      .map_err(|reason| CommonError::InvalidData(reason).into())
  }

  /// The founding quorum these properties describe, checked:
  /// - neither field, or both: one without the other would read as an unfounded,
  ///   unkeyed network and open the development-mode root to anyone;
  /// - not alongside a progenitor key: two roots, and the progenitor's own profile could
  ///   not be created;
  /// - distinct keys, and a quorum of more than half of them: two disjoint quorums cannot
  ///   both exist, and one key alone seats anyone only on a network founded by one key
  ///   (1 of 1), which the network declares.
  pub fn founding_quorum(&self) -> Result<Option<FoundingQuorum>, String> {
    let (strings, quorum) = match (&self.founding_keys, self.founding_quorum) {
      (None, None) => return Ok(None),
      (Some(keys), Some(quorum)) => (keys, quorum),
      _ => return Err("founding_keys and founding_quorum are set together or not at all".into()),
    };
    if self.progenitor_pubkey.is_some() {
      return Err("a founded network has no progenitor_pubkey".into());
    }
    let mut keys: Vec<AgentPubKey> = Vec::with_capacity(strings.len());
    for s in strings {
      keys.push(AgentPubKey::try_from(s.clone()).map_err(|err| err.to_string())?);
    }
    FoundingQuorum::checked(keys, quorum).map(Some)
  }

  /// Returns the configured progenitor public key, or `None` when not set (e.g. dev mode).
  pub fn get_progenitor_pubkey() -> ExternResult<Option<AgentPubKey>> {
    match DnaProperties::get()?.progenitor_pubkey {
      None => Ok(None),
      Some(s) => AgentPubKey::try_from(s)
        .map(Some)
        .map_err(|err| CommonError::HoloHash(err).into()),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn founded(
    progenitor: Option<&str>,
    keys: Option<Vec<String>>,
    quorum: Option<u8>,
  ) -> DnaProperties {
    DnaProperties {
      progenitor_pubkey: progenitor.map(|p| p.to_string()),
      founding_keys: keys,
      founding_quorum: quorum,
    }
  }

  fn keys(n: u8) -> Vec<String> {
    (1..=n)
      .map(|i| AgentPubKey::from_raw_32(vec![i; 32]).to_string())
      .collect()
  }

  /// Spike for #616: only a whole, strong configuration founds a network.
  #[test]
  fn a_founding_quorum_is_whole_and_strong_or_refused() {
    assert_eq!(founded(None, None, None).founding_quorum(), Ok(None));
    assert_eq!(
      founded(None, Some(keys(3)), Some(2))
        .founding_quorum()
        .unwrap()
        .unwrap()
        .quorum,
      2
    );
    assert_eq!(
      founded(None, Some(keys(5)), Some(3))
        .founding_quorum()
        .unwrap()
        .unwrap()
        .keys
        .len(),
      5
    );
    // Half-configured, either way round.
    assert!(founded(None, None, Some(2)).founding_quorum().is_err());
    assert!(founded(None, Some(keys(3)), None)
      .founding_quorum()
      .is_err());
    // Two roots.
    let progenitor = AgentPubKey::from_raw_32(vec![9; 32]).to_string();
    assert!(founded(Some(&progenitor), Some(keys(3)), Some(2))
      .founding_quorum()
      .is_err());
    // One key seats anyone; half of them makes two quorums; more than all seats nobody.
    assert!(founded(None, Some(keys(3)), Some(1))
      .founding_quorum()
      .is_err());
    assert!(founded(None, Some(keys(4)), Some(2))
      .founding_quorum()
      .is_err());
    assert!(founded(None, Some(keys(3)), Some(4))
      .founding_quorum()
      .is_err());
    // A key listed twice.
    let mut twice = keys(3);
    twice[2] = twice[0].clone();
    assert!(founded(None, Some(twice), Some(2))
      .founding_quorum()
      .is_err());
  }

  /// A hand-written mirror of `conversation_integrity::Properties`
  /// (`dnas/conversation/zomes/integrity/conversation/src/lib.rs` line 16), copied field
  /// for field. A mirror rather than a dependency, because the shared DNA must not depend
  /// on a conversation DNA.
  #[derive(Serialize, Deserialize, SerializedBytes, Debug, Clone)]
  struct ConversationProperties {
    progenitor: AgentPubKey,
    conversation_id: String,
  }

  /// Models a `workdir/happ.yaml` that has gained a property this struct does not declare.
  /// Not speculative: separating an admin progenitor from a membrane signer is exactly the
  /// shape the membrane management work introduces.
  #[derive(Serialize, Deserialize, SerializedBytes, Debug, Clone)]
  struct WidenedProperties {
    progenitor_pubkey: Option<String>,
    membrane_progenitor: Option<String>,
  }

  /// The trap. Before `deny_unknown_fields` this returned `Ok(None)`, which
  /// `get_progenitor_pubkey` reports as an unconfigured DNA.
  #[test]
  fn conversation_properties_are_rejected() {
    let conversation = ConversationProperties {
      progenitor: AgentPubKey::from_raw_36(vec![0; 36]),
      conversation_id: "a-conversation".to_string(),
    };

    let bytes =
      SerializedBytes::try_from(conversation).expect("conversation properties should serialize");

    if let Ok(props) = DnaProperties::try_from(bytes) {
      panic!(
        "conversation properties deserialized as DnaProperties: {:?}, so deny_unknown_fields \
         is not doing its job",
        props
      );
    }
  }

  /// The one that matters most. Eleven crates depend on this reading correctly.
  /// `workdir/happ.yaml` line 15 is an explicit null, so the unset case is the live one.
  #[test]
  fn shared_dna_properties_still_deserialize() {
    let unset = DnaProperties {
      progenitor_pubkey: None,
      founding_keys: None,
      founding_quorum: None,
    };
    let bytes = SerializedBytes::try_from(unset).expect("unset should serialize");
    let read = DnaProperties::try_from(bytes).expect("unset progenitor must still deserialize");
    assert_eq!(read.progenitor_pubkey, None);

    let set = DnaProperties {
      progenitor_pubkey: Some("uhCAkSomeAgentKey".to_string()),
      founding_keys: None,
      founding_quorum: None,
    };
    let bytes = SerializedBytes::try_from(set).expect("set should serialize");
    let read = DnaProperties::try_from(bytes).expect("set progenitor must still deserialize");
    assert_eq!(
      read.progenitor_pubkey,
      Some("uhCAkSomeAgentKey".to_string())
    );
  }

  /// Documents the coupling cost as an executable fact. When this starts failing in
  /// earnest, the fix is to add the new field to `DnaProperties`, not to remove the
  /// attribute.
  #[test]
  fn additional_properties_are_rejected() {
    let widened = WidenedProperties {
      progenitor_pubkey: None,
      membrane_progenitor: Some("uhCAkSomeSignerKey".to_string()),
    };

    let bytes = SerializedBytes::try_from(widened).expect("widened should serialize");

    if DnaProperties::try_from(bytes).is_ok() {
      panic!("a widened properties map deserialized, so deny_unknown_fields is not live");
    }
  }
}
