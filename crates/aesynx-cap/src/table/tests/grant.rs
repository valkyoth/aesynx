use aesynx_abi::{ObjectId, PrincipalId};

use super::{TestAudit, TestLiveAuthority, insert_root};
use crate::{
    CapAuditAction, CapKind, CapPerms, CapTableError, CapabilityTable, RootCapabilitySpec,
};

#[test]
fn table_grants_child_into_receiver_table_with_audit() -> Result<(), CapTableError> {
    let mut sender = CapabilityTable::<4>::new();
    let mut receiver = CapabilityTable::<2>::new();
    let root = insert_root(&mut sender)?;
    let mut audit = TestAudit::default();
    let live = TestLiveAuthority::matching_root();

    let receiver_cap = sender.grant_to_table_with_audit(
        root,
        &mut receiver,
        PrincipalId::new(2),
        &live,
        &mut audit,
    )?;
    assert_eq!(sender.occupied_slots(), 1);
    assert_eq!(receiver.occupied_slots(), 1);
    assert!(receiver.check(receiver_cap, CapPerms::READ).is_ok());
    assert_eq!(
        receiver.check(receiver_cap, CapPerms::GRANT).map(|_| ()),
        Err(CapTableError::MissingPermission)
    );
    assert_eq!(audit.len(), 1);
    assert_eq!(audit.first_action(), Some(CapAuditAction::Grant));
    Ok(())
}

#[test]
fn cross_table_grant_rejects_missing_grant_permission_without_receiver_mutation()
-> Result<(), CapTableError> {
    let mut sender = CapabilityTable::<4>::new();
    let mut receiver = CapabilityTable::<2>::new();
    let source = sender.insert_root_with_audit(
        RootCapabilitySpec {
            object_id: ObjectId::new(42),
            kind: CapKind::Memory,
            owner: PrincipalId::new(1),
            perms: CapPerms::READ,
            object_generation: 1,
            revocation_epoch: 0,
        },
        &mut TestAudit::default(),
    )?;
    let mut audit = TestAudit::default();
    let live = TestLiveAuthority::matching_root();

    assert_eq!(
        sender.grant_to_table_with_audit(
            source,
            &mut receiver,
            PrincipalId::new(2),
            &live,
            &mut audit,
        ),
        Err(CapTableError::MissingPermission)
    );
    assert_eq!(receiver.occupied_slots(), 0);
    assert_eq!(audit.len(), 0);
    Ok(())
}
