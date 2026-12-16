use std::collections::{BTreeMap, BTreeSet};

pub mod gh_exec;
pub mod github;
pub mod state;
pub mod verify;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrGithubAction {
    Fetch,
    Reconcile,
    Describe,
    Reply,
    Resolve,
    Comment,
}

impl PrGithubAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fetch => "fetch",
            Self::Reconcile => "reconcile",
            Self::Describe => "describe",
            Self::Reply => "reply",
            Self::Resolve => "resolve",
            Self::Comment => "comment",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PrGithubFlags {
    pub values: BTreeMap<String, String>,
    pub bools: BTreeSet<String>,
}

impl PrGithubFlags {
    pub fn str_opt(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub fn bool_flag(&self, name: &str) -> bool {
        self.bools.contains(name)
    }
}
