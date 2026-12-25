use super::*;

#[test]
fn bounded_revoke_cannot_sweep_the_table_or_change_the_registry() -> Result<(), &'static str> {
    use aesynx_abi::VirtAddr;
    use aesynx_cap::{CapTableError, DeriveRequest, ObjectBoundedRange};

    let mut registry = ObjectRegistry::<1>::new();
    let id = object_id(1);
    let record = registry
        .create(ObjectCreate::memory(id, owner(0)))
        .map_err(|_| "create")?;
    let mut table = CapabilityTable::<2>::new();
    let root = mint(
        &mut table,
        id,
        CapKind::Memory,
        CapPerms::DERIVE.union(CapPerms::REVOKE),
        record.generation(),
        record.revocation_epoch(),
    )
    .map_err(|_| "mint")?;
    let range =
        ObjectBoundedRange::new_within_extent(VirtAddr::new(16), 16, VirtAddr::new(0), 4096)
            .map_err(|_| "range")?;
    let child = table
        .derive_with_audit(
            root,
            DeriveRequest::bounded(CapPerms::REVOKE, PrincipalId::new(7), range),
            &registry,
            &mut MintAudit::default(),
        )
        .map_err(|_| "derive")?;
    let mut audit = MintAudit::default();
    for target in [root, child] {
        assert_eq!(
            table.revoke_with_audit(child, target, &registry, &mut audit),
            Err(CapTableError::Revoke(RevocationError::ScopeTooNarrow))
        );
    }
    assert!(audit.0.is_none());
    assert_eq!(table.occupied_slots(), 2);
    let cap = table.get(child).map_err(|_| "child")?;
    assert_eq!(
        registry.revoke_object_live(cap, id),
        Err(RevocationError::ScopeTooNarrow)
    );
    assert_eq!(registry.get(id), Ok(record));
    assert_eq!(
        table.revoke_with_audit(root, child, &registry, &mut audit),
        Ok(2)
    );
    Ok(())
}

#[test]
fn registry_requires_object_and_revoke_permission() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<2>::new();
    let first = registry.create(ObjectCreate::endpoint(object_id(1), owner(0)))?;
    let other = registry.create(ObjectCreate::endpoint(object_id(2), owner(0)))?;
    let mut table = CapabilityTable::<2>::new();
    for (perms, target, expected) in [
        (
            CapPerms::READ,
            first,
            RevocationError::MissingRevokePermission,
        ),
        (CapPerms::REVOKE, other, RevocationError::WrongObject),
    ] {
        let id = mint(
            &mut table,
            first.object_id(),
            CapKind::Endpoint,
            perms,
            first.generation(),
            first.revocation_epoch(),
        )?;
        let cap = table
            .get(id)
            .map_err(|_| ObjectRegistryError::ObjectNotFound)?;
        assert_eq!(
            registry.revoke_object_live(cap, target.object_id()),
            Err(expected)
        );
        assert_eq!(registry.get(first.object_id())?, first);
        assert_eq!(registry.get(other.object_id())?, other);
    }
    Ok(())
}

#[test]
fn mismatched_kind_cannot_advance_a_live_object_epoch() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<1>::new();
    let endpoint = registry.create(ObjectCreate::endpoint(object_id(1), owner(0)))?;
    let mut table = CapabilityTable::<1>::new();
    let id = mint(
        &mut table,
        endpoint.object_id(),
        CapKind::Memory,
        CapPerms::REVOKE,
        endpoint.generation(),
        endpoint.revocation_epoch(),
    )?;
    let cap = table
        .get(id)
        .map_err(|_| ObjectRegistryError::ObjectNotFound)?;
    assert_eq!(
        registry.revoke_object_live(cap, endpoint.object_id()),
        Err(RevocationError::WrongObject)
    );
    assert_eq!(registry.get(endpoint.object_id())?, endpoint);
    Ok(())
}

#[test]
fn registry_can_retire_the_last_epoch_only_once() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<1>::new();
    let endpoint = registry.create(
        ObjectCreate::endpoint(object_id(1), owner(0)).with_revocation_epoch(u64::MAX - 1),
    )?;
    let mut table = CapabilityTable::<1>::new();
    let id = mint(
        &mut table,
        endpoint.object_id(),
        CapKind::Endpoint,
        CapPerms::REVOKE,
        endpoint.generation(),
        endpoint.revocation_epoch(),
    )?;
    let cap = table
        .get(id)
        .map_err(|_| ObjectRegistryError::ObjectNotFound)?;
    assert_eq!(
        registry.revoke_object_live(cap, endpoint.object_id()),
        Ok(u64::MAX)
    );
    assert_eq!(
        registry.revoke_object_live(cap, endpoint.object_id()),
        Err(RevocationError::AuthorityRevoked)
    );
    assert_eq!(
        registry.get(endpoint.object_id())?.revocation_epoch(),
        u64::MAX
    );
    Ok(())
}

#[test]
fn recreating_an_id_in_another_slot_does_not_restore_old_access() -> Result<(), ObjectRegistryError>
{
    let mut registry = ObjectRegistry::<2>::new();
    let mut table = CapabilityTable::<2>::new();
    let request = ObjectCreate::endpoint(object_id(1), owner(0));
    let first = registry.create(request)?;
    let old = mint(
        &mut table,
        first.object_id(),
        CapKind::Endpoint,
        CapPerms::READ.union(CapPerms::REVOKE),
        first.generation(),
        first.revocation_epoch(),
    )?;
    let old_cap = table
        .get(old)
        .map_err(|_| ObjectRegistryError::ObjectNotFound)?;
    assert_eq!(registry.resolve_capability(old_cap, CapPerms::READ)?, first);

    registry.delete(first.object_id())?;
    // Fill the original slot, then recreate the same ID in a previously unused slot.
    let other = registry.create(ObjectCreate::queue(object_id(2), owner(0)))?;
    let replacement = registry.create(request)?;
    assert_eq!(
        registry.resolve_capability(old_cap, CapPerms::READ),
        Err(ObjectRegistryError::StaleObjectGeneration)
    );
    assert!(replacement.generation() > first.generation());
    assert_eq!(
        registry.revoke_object_live(old_cap, replacement.object_id()),
        Err(RevocationError::StaleAuthority)
    );
    assert_eq!(registry.get(replacement.object_id())?, replacement);
    assert_eq!(registry.get(other.object_id())?, other);

    let new = mint(
        &mut table,
        replacement.object_id(),
        CapKind::Endpoint,
        CapPerms::READ,
        replacement.generation(),
        replacement.revocation_epoch(),
    )?;
    let new_cap = table
        .get(new)
        .map_err(|_| ObjectRegistryError::ObjectNotFound)?;
    assert_eq!(
        registry.resolve_capability(new_cap, CapPerms::READ)?,
        replacement
    );
    Ok(())
}

#[test]
fn deleting_an_older_object_never_lowers_the_generation_floor() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<2>::new();
    let old = registry.create(ObjectCreate::queue(object_id(1), owner(0)))?;
    let request = ObjectCreate::memory(object_id(2), owner(0));
    let mut object = registry.create(request)?;
    for _ in 0..5 {
        registry.delete(object.object_id())?;
        let next = registry.create(request)?;
        assert!(next.generation() > object.generation());
        object = next;
    }
    registry.delete(object.object_id())?;
    registry.delete(old.object_id())?;
    assert!(registry.create(request)?.generation() > object.generation());
    Ok(())
}
