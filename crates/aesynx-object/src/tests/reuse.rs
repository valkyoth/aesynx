use super::*;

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
        CapPerms::READ,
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
