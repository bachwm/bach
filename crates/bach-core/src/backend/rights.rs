use rustix::process::{DumpableBehavior, dumpable_behavior, set_dumpable_behavior};
use rustix::thread::{CapabilitySet, CapabilitySets, capabilities, set_capabilities};

pub fn leave_the_display_to_the_seat() -> Result<(), String> {
    let held = capabilities(None).map_err(|e| format!("cannot read this program's rights: {e}"))?;
    match without_administration(held) {
        Some(less) => set_capabilities(None, less)
            .map_err(|e| format!("cannot give up the rights of an administrator: {e}")),
        None => Ok(()),
    }
}

pub fn without_administration(held: CapabilitySets) -> Option<CapabilitySets> {
    let administration = CapabilitySet::SYS_ADMIN;
    let less = CapabilitySets {
        effective: held.effective.difference(administration),
        permitted: held.permitted.difference(administration),
        inheritable: held.inheritable.difference(administration),
    };
    let changed = less.effective != held.effective
        || less.permitted != held.permitted
        || less.inheritable != held.inheritable;
    changed.then_some(less)
}

pub struct MemoryFiles {
    allowed: bool,
}

impl MemoryFiles {
    pub fn as_they_are() -> Self {
        Self {
            allowed: dumpable_behavior() == Ok(DumpableBehavior::Dumpable),
        }
    }

    pub fn none_while(&self, locked: bool) -> Result<(), String> {
        let wanted = match (locked, self.allowed) {
            (true, _) => DumpableBehavior::NotDumpable,
            (false, true) => DumpableBehavior::Dumpable,
            (false, false) => return Ok(()),
        };
        set_dumpable_behavior(wanted)
            .map_err(|e| format!("cannot say whether a crash may leave a memory file: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sets(effective: CapabilitySet, permitted: CapabilitySet) -> CapabilitySets {
        CapabilitySets {
            effective,
            permitted,
            inheritable: CapabilitySet::empty(),
        }
    }

    #[test]
    fn only_the_right_of_an_administrator_is_given_up() {
        let all = CapabilitySet::SYS_ADMIN | CapabilitySet::KILL | CapabilitySet::SYS_TTY_CONFIG;
        let rest = CapabilitySet::KILL | CapabilitySet::SYS_TTY_CONFIG;
        let less = without_administration(CapabilitySets {
            effective: all,
            permitted: all,
            inheritable: all,
        })
        .unwrap();
        assert_eq!(less.effective, rest);
        assert_eq!(less.permitted, rest);
        assert_eq!(less.inheritable, rest);
    }

    #[test]
    fn a_right_that_is_only_permitted_is_given_up_too() {
        let less = without_administration(sets(CapabilitySet::KILL, CapabilitySet::all())).unwrap();
        assert_eq!(less.effective, CapabilitySet::KILL);
        assert!(!less.permitted.contains(CapabilitySet::SYS_ADMIN));
        assert!(less.permitted.contains(CapabilitySet::KILL));
    }

    #[test]
    fn a_program_without_that_right_is_left_as_it_is() {
        let plain = sets(CapabilitySet::KILL, CapabilitySet::KILL);
        assert!(without_administration(plain).is_none());
        assert!(
            without_administration(sets(CapabilitySet::empty(), CapabilitySet::empty())).is_none()
        );
    }

    #[test]
    fn a_crash_leaves_no_memory_file_while_the_session_is_locked() {
        let before = dumpable_behavior().unwrap();
        let files = MemoryFiles::as_they_are();
        assert_eq!(files.allowed, before == DumpableBehavior::Dumpable);
        files.none_while(true).unwrap();
        let locked = dumpable_behavior();
        files.none_while(false).unwrap();
        assert_eq!(locked, Ok(DumpableBehavior::NotDumpable));
        assert_eq!(dumpable_behavior(), Ok(before));
        let never = MemoryFiles { allowed: false };
        never.none_while(true).unwrap();
        never.none_while(false).unwrap();
        let after = dumpable_behavior();
        files.none_while(false).unwrap();
        assert_eq!(after, Ok(DumpableBehavior::NotDumpable));
    }

    #[test]
    fn after_giving_it_up_the_thread_cannot_get_it_back() {
        std::thread::spawn(|| {
            leave_the_display_to_the_seat().unwrap();
            let now = capabilities(None).unwrap();
            assert!(!now.effective.contains(CapabilitySet::SYS_ADMIN));
            assert!(!now.permitted.contains(CapabilitySet::SYS_ADMIN));
            let back = CapabilitySets {
                effective: now.effective | CapabilitySet::SYS_ADMIN,
                permitted: now.permitted | CapabilitySet::SYS_ADMIN,
                inheritable: now.inheritable,
            };
            assert!(set_capabilities(None, back).is_err());
            leave_the_display_to_the_seat().unwrap();
        })
        .join()
        .unwrap();
    }
}
