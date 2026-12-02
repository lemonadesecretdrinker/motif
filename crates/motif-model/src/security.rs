//! Seams for data-centric security. Milestone 1 carries labels and asks a
//! policy decision point about every read and write, but ships only an
//! allow-all policy. A `stanag4774` crate will give [`SecurityLabel`] its full
//! structure and a cedar-based PDP will replace [`AllowAll`].

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A confidentiality label in the shape of a STANAG 4774 label: a policy
/// identifier, a classification and named category sets (releasability,
/// caveats and so on). Kept deliberately open until the 4774 crate lands.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityLabel {
    pub policy_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classification: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub categories: BTreeMap<String, Vec<String>>,
}

/// Who is acting. Every command carries one, so audit and attribute-based
/// access control always have a subject.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Actor {
    pub id: String,
    pub kind: ActorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Person,
    Agent,
    /// An importer or other automated process acting for a person.
    Process,
}

impl Actor {
    pub fn person(id: impl Into<String>) -> Self {
        Actor {
            id: id.into(),
            kind: ActorKind::Person,
        }
    }
    pub fn process(id: impl Into<String>) -> Self {
        Actor {
            id: id.into(),
            kind: ActorKind::Process,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Read,
    Create,
    Update,
    Delete,
    /// Change an object's label.
    Relabel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Permit,
    Deny { reason: String },
}

/// Decides whether an actor may perform an action on an object carrying a label.
pub trait PolicyDecisionPoint: Send + Sync {
    fn decide(&self, actor: &Actor, action: Action, label: Option<&SecurityLabel>) -> Decision;
}

/// The milestone 1 policy: everything is permitted.
#[derive(Clone, Copy, Debug, Default)]
pub struct AllowAll;

impl PolicyDecisionPoint for AllowAll {
    fn decide(&self, _: &Actor, _: Action, _: Option<&SecurityLabel>) -> Decision {
        Decision::Permit
    }
}
