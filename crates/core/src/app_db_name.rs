//! The app database's file name (docs/0088 D2).
//!
//! A release build keeps `usage.db`. A sealed build names the file after
//! its migration chain, `usage-<hash of the schema statements>.db`, so a
//! branch with a different schema starts a fresh database in the dev
//! profile instead of migrating, or misreading, another branch's.

use crate::identity::Identity;

const RELEASE_NAME: &str = "usage.db";

/// FNV-1a, 64 bit: stable across Rust versions, unlike `DefaultHasher`.
fn fnv1a(statements: &[&str]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for statement in statements {
        for byte in statement.bytes().chain(std::iter::once(0)) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// The database file name for `identity` and the schema `statements`.
pub fn db_file_name(identity: Identity, statements: &[&str]) -> String {
    match identity {
        Identity::Release => RELEASE_NAME.to_string(),
        Identity::Debug => format!("usage-{:016x}.db", fnv1a(statements)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_keeps_usage_db() {
        assert_eq!(db_file_name(Identity::Release, &["a"]), "usage.db");
        assert_eq!(db_file_name(Identity::Release, &["b"]), "usage.db");
    }

    #[test]
    fn a_changed_statement_changes_the_sealed_name() {
        let a = db_file_name(Identity::Debug, &["create table t(a)", "x"]);
        let b = db_file_name(Identity::Debug, &["create table t(a, b)", "x"]);
        assert_ne!(a, b);
        assert_eq!(
            a,
            db_file_name(Identity::Debug, &["create table t(a)", "x"])
        );
        assert!(a.starts_with("usage-") && a.ends_with(".db"));
    }

    #[test]
    fn statement_boundaries_matter() {
        assert_ne!(
            db_file_name(Identity::Debug, &["ab", "c"]),
            db_file_name(Identity::Debug, &["a", "bc"])
        );
    }

    /// Step `n` of the chain sets `user_version = n`, so the table the
    /// migration walks and the table the name hashes cannot drift apart
    /// from the version numbers.
    #[test]
    fn every_chain_step_sets_its_own_user_version() {
        for (index, statements) in crate::app_db::SCHEMA_STEPS.iter().enumerate() {
            assert!(
                statements.contains(&format!("PRAGMA user_version = {};", index + 1)),
                "step {} does not set user_version = {}",
                index + 1,
                index + 1
            );
        }
    }

    #[test]
    fn the_real_chain_names_a_sealed_file() {
        let name = crate::app_db::db_file_name_for(Identity::Debug);
        assert!(name.starts_with("usage-"));
        assert_eq!(
            crate::app_db::db_file_name_for(Identity::Release),
            "usage.db"
        );
    }
}
