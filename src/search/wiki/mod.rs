//! Wiki-style note links: parsing, SQLite storage and background indexing.

mod index;
mod parser;
mod repository;
mod rewrite;

pub(crate) use index::{GraphData, VaultTargets, WikiIndex};
pub(crate) use parser::extract_links;
pub(crate) use parser::LinkKind;
pub(crate) use repository::{BacklinkRow, LinkRow};
#[cfg(test)]
pub(crate) use repository::GraphLinkRow;
pub(crate) use rewrite::{
    apply_link_rewrite_edits, collect_multi_link_rewrite_edits, relative_link_between,
};
#[cfg(test)]
pub(crate) use rewrite::collect_link_rewrite_edits;

#[cfg(test)]
mod tests;
