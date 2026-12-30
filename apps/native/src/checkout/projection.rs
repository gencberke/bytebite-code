use bytebite_code_contracts::BranchEntry;
pub(super) use bytebite_code_native_client::workspace_access::checkout::{
    Inventory, STALE, launch_matches,
};

/// Match the beta picker's bounded list. Search covers all rows and a
/// case-sensitive exact match always wins, even after the visible limit.
pub(super) fn search<'a>(
    entries: &'a [BranchEntry],
    name: &str,
) -> (Vec<&'a BranchEntry>, usize, bool) {
    let needle = name.to_lowercase();
    let exact = entries.iter().find(|e| e.name == name);
    let mut shown: Vec<_> = exact.into_iter().collect();
    let mut more = 0;
    for row in entries {
        if row.name == name || !needle.is_empty() && !row.name.to_lowercase().contains(&needle) {
            continue;
        }
        if shown.len() < 100 {
            shown.push(row);
        } else {
            more += 1;
        }
    }
    (shown, more, exact.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_name_appears_first_even_past_the_default_limit() {
        let mut branches: Vec<_> = (0..110)
            .map(|i| BranchEntry {
                name: format!("topic-{i}"),
                current: false,
                worktree: None,
            })
            .collect();
        branches.push(BranchEntry {
            name: "topic".into(),
            current: false,
            worktree: Some("/other".into()),
        });
        let (rows, more, exact) = search(&branches, "topic");
        assert_eq!(rows[0].name, "topic");
        assert_eq!((rows.len(), more, exact), (100, 11, true));
    }
}
