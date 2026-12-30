//! A fork ticket binds the first reviewed revision to one session response.
//! Only explicit Fork clicks consult it. There is no startup dispatch queue.
use super::{DraftKey, Peer, drafts::Drafts};
use rusqlite::params;

const STORAGE: &str = "Cannot verify the fork request on this computer. Check local storage.";

#[derive(Clone, PartialEq)]
pub(super) struct Ticket {
    pub(super) intent: String,
    pub(super) revision: String,
}

impl Peer {
    pub fn can_fork(&self) -> bool {
        // SessionChanges is the only projection carrying verifiable lineage.
        self.manage() && self.history_updates
    }
}

impl Ticket {
    fn valid(&self) -> bool {
        (1..=128).contains(&self.intent.len())
            && self
                .intent
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            && (1..=256).contains(&self.revision.encode_utf16().count())
    }
}

impl Drafts {
    pub(super) fn reserve_fork(
        &self,
        key: &DraftKey,
        turn: &str,
        revision: &str,
    ) -> Result<Ticket, &'static str> {
        let fresh = Ticket {
            intent: uuid::Uuid::new_v4().to_string(),
            revision: revision.into(),
        };
        if key.starting
            || [turn, key.session.as_str()]
                .iter()
                .any(|s| s.is_empty() || s.contains('\0'))
            || !fresh.valid()
        {
            return Err(STORAGE);
        }
        let address = key.address();
        let mut db = self.db()?;
        if self
            .directory
            .borrow()
            .as_ref()
            .is_some_and(|d| d.revoked(&key.peer))
        {
            return Err(STORAGE);
        }
        let tx = db.transaction().map_err(|_| STORAGE)?;
        tx.execute(
            "INSERT INTO remote_forks(address,turn_id,intent,revision) VALUES(?,?,?,?)
                    ON CONFLICT(address,turn_id) DO NOTHING",
            params![address, turn, fresh.intent, fresh.revision],
        )
        .map_err(|_| STORAGE)?;
        let saved = tx
            .query_row(
                "SELECT intent,revision FROM remote_forks WHERE address=? AND turn_id=?",
                params![address, turn],
                |r| {
                    Ok(Ticket {
                        intent: r.get(0)?,
                        revision: r.get(1)?,
                    })
                },
            )
            .map_err(|_| STORAGE)?;
        if !saved.valid() {
            return Err(STORAGE);
        }
        tx.commit().map_err(|_| STORAGE)?;
        Ok(saved)
    }

    pub(super) fn finish_fork(
        &self,
        key: &DraftKey,
        turn: &str,
        ticket: &Ticket,
    ) -> Result<(), &'static str> {
        let db = self.db()?;
        if key.starting
            || !ticket.valid()
            || self
                .directory
                .borrow()
                .as_ref()
                .is_some_and(|d| d.revoked(&key.peer))
        {
            return Err(STORAGE);
        }
        let changed=db.execute(
            "DELETE FROM remote_forks WHERE address=? AND turn_id=? AND intent=? AND revision=?",
            params![key.address(),turn,ticket.intent,ticket.revision]).map_err(|_|STORAGE)?;
        (changed == 1).then_some(()).ok_or(STORAGE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_and_changed_model_reuse_only_the_original_point_and_grant() {
        let dir = tempfile::tempdir().unwrap();
        let mut key = DraftKey::test_key();
        let first = Drafts::open(dir.path())
            .reserve_fork(&key, "a", "old")
            .unwrap();
        key.epoch = "new epoch".into();
        let db = Drafts::open(dir.path());
        let retry = db.reserve_fork(&key, "a", "changed").unwrap();
        assert_eq!(first.intent, retry.intent);
        assert_eq!(retry.revision, "old");
        let different = db.reserve_fork(&key, "b", "changed").unwrap();
        assert_ne!(first.intent, different.intent);
        assert!(db.finish_fork(&key, "a", &different).is_err());
        let changes: [fn(&mut DraftKey); 3] = [
            |k: &mut DraftKey| k.peer.grant_id.push('2'),
            |k: &mut DraftKey| k.peer.account_id.push('2'),
            |k: &mut DraftKey| k.session.push('2'),
        ];
        for mutate in changes {
            let mut other = key.clone();
            mutate(&mut other);
            assert_ne!(
                db.reserve_fork(&other, "a", "new").unwrap().intent,
                first.intent
            );
        }
        db.finish_fork(&key, "a", &first).unwrap();
        assert_ne!(
            db.reserve_fork(&key, "a", "changed").unwrap().intent,
            first.intent
        );
        db.clear().unwrap();
        assert!(db.finish_fork(&key, "b", &different).is_err());
    }

    #[test]
    fn closing_a_local_ticket_neither_creates_a_new_fork_nor_retires_a_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let key = DraftKey::test_key();
        let first = db.reserve_fork(&key, "point", "rev").unwrap();
        let mut other = key.clone();
        other.peer.grant_id.push('2');
        assert!(db.finish_fork(&other, "point", &first).is_err());
        assert!(db.finish_fork(&key, "other", &first).is_err());
        let mut stale = first.clone();
        stale.revision.push('2');
        assert!(db.finish_fork(&key, "point", &stale).is_err());
        db.finish_fork(&key, "point", &first).unwrap();
        let count: i64 = db
            .db()
            .unwrap()
            .query_row("SELECT count(*) FROM remote_forks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
        let new = db.reserve_fork(&key, "point", "rev").unwrap();
        assert_ne!(new.intent, first.intent);
        assert!(db.finish_fork(&key, "point", &first).is_err());
        assert_eq!(
            db.reserve_fork(&key, "point", "rev").unwrap().intent,
            new.intent
        );
    }

    #[test]
    fn damaged_ticket_blocks_a_second_creation() {
        let dir = tempfile::tempdir().unwrap();
        let db = Drafts::open(dir.path());
        let key = DraftKey::test_key();
        db.reserve_fork(&key, "a", "old").unwrap();
        db.db()
            .unwrap()
            .execute("UPDATE remote_forks SET intent='not valid'", [])
            .unwrap();
        assert!(db.reserve_fork(&key, "a", "new").is_err());
    }
}
