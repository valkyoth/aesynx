use alloc::format;

use aesynx_abi::{CapId, CoreId, ObjectId, PrincipalId};
use aesynx_cap::{
    CapAuditAction, CapAuditError, CapAuditEvent, CapAuditLog, CapKind, CapPerms, CapabilityTable,
    RevocationEpochStore, RevocationError, RootCapabilitySpec,
};

use crate::{KernelObject, ObjectCreate, ObjectRegistry, ObjectRegistryError};

mod reuse;

#[derive(Default)]
struct MintAudit(Option<CapAuditEvent>);

impl CapAuditLog for MintAudit {
    fn record(&mut self, event: CapAuditEvent) -> Result<(), CapAuditError> {
        if self.0.is_some() {
            return Err(CapAuditError::Rejected);
        }
        self.0 = Some(event);
        Ok(())
    }
}

fn mint<const N: usize>(
    table: &mut CapabilityTable<N>,
    object_id: ObjectId,
    kind: CapKind,
    perms: CapPerms,
    object_generation: u32,
    revocation_epoch: u64,
) -> Result<CapId, ObjectRegistryError> {
    let mut audit = MintAudit::default();
    let id = table
        .insert_root_with_audit(
            RootCapabilitySpec {
                object_id,
                kind,
                owner: PrincipalId::new(7),
                perms,
                object_generation,
                revocation_epoch,
            },
            &mut audit,
        )
        .map_err(|_| ObjectRegistryError::ObjectNotFound)?;
    assert_eq!(
        audit.0.map(|event| (event.action, event.object_id)),
        Some((CapAuditAction::Mint, object_id))
    );
    Ok(id)
}

fn object_id(value: u128) -> ObjectId {
    ObjectId::new(value)
}

fn owner(value: u32) -> CoreId {
    CoreId::new(value)
}

#[test]
fn registry_creates_lists_and_deletes_local_objects() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<4>::new();
    let memory = registry.create(ObjectCreate::memory(object_id(1), owner(0)))?;
    let endpoint = registry.create(ObjectCreate::endpoint(object_id(2), owner(0)))?;
    let queue = registry.create(ObjectCreate::queue(object_id(3), owner(1)))?;
    let task = registry.create(ObjectCreate::task_placeholder(object_id(4), owner(1)))?;

    assert_eq!(registry.len(), 4);
    assert_eq!(memory.object_id(), object_id(1));
    assert_eq!(endpoint.owner_core(), owner(0));
    assert_eq!(queue.owner_core(), owner(1));
    assert_eq!(task.generation(), 1);
    assert_eq!(task.revocation_epoch(), 0);

    let mut listed = [memory; 4];
    let listed_count = registry.list(&mut listed)?;
    assert_eq!(listed_count, 4);
    assert!(
        listed
            .iter()
            .any(|record| record.object_id() == object_id(4))
    );

    let deleted = registry.delete(object_id(3))?;
    assert_eq!(deleted.object_id(), object_id(3));
    assert_eq!(registry.len(), 3);
    assert_eq!(
        registry.get(object_id(3)),
        Err(ObjectRegistryError::ObjectNotFound)
    );
    let recreated = registry.create(ObjectCreate::queue(object_id(3), owner(1)))?;
    assert_eq!(recreated.object_id(), object_id(3));
    assert_eq!(recreated.generation(), deleted.generation() + 1);
    assert_eq!(registry.len(), 4);

    Ok(())
}

#[test]
fn registry_recycles_deleted_slots_with_new_generations() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<1>::new();
    let first = registry.create(ObjectCreate::endpoint(object_id(9), owner(0)))?;
    let deleted = registry.delete(first.object_id())?;

    assert_eq!(deleted, first);
    assert!(registry.is_empty());

    let second = registry.create(ObjectCreate::endpoint(object_id(9), owner(0)))?;

    assert_eq!(second.object_id(), first.object_id());
    assert_eq!(second.generation(), first.generation() + 1);
    Ok(())
}

#[test]
fn registry_rejects_invalid_duplicate_and_over_capacity_objects() -> Result<(), ObjectRegistryError>
{
    let mut registry = ObjectRegistry::<1>::new();

    assert_eq!(
        registry.create(ObjectCreate::memory(ObjectId::new(0), owner(0))),
        Err(ObjectRegistryError::InvalidObjectId)
    );

    registry.create(ObjectCreate::memory(object_id(1), owner(0)))?;
    assert_eq!(
        registry.create(ObjectCreate::endpoint(object_id(1), owner(0))),
        Err(ObjectRegistryError::DuplicateObject)
    );
    assert_eq!(
        registry.create(ObjectCreate::endpoint(object_id(2), owner(0))),
        Err(ObjectRegistryError::RegistryFull)
    );

    Ok(())
}

#[test]
fn registry_list_is_validate_then_commit() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<2>::new();
    let memory = registry.create(ObjectCreate::memory(object_id(1), owner(0)))?;
    registry.create(ObjectCreate::endpoint(object_id(2), owner(0)))?;
    let mut too_small = [memory; 1];

    assert_eq!(
        registry.list(&mut too_small),
        Err(ObjectRegistryError::OutputTooSmall)
    );
    assert_eq!(too_small[0], memory);

    Ok(())
}

#[test]
fn object_capabilities_resolve_to_live_registry_objects() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<2>::new();
    let memory = registry.create(ObjectCreate::memory(object_id(1), owner(0)))?;
    let mut table = CapabilityTable::<2>::new();
    let cap_id = mint(
        &mut table,
        memory.object_id(),
        CapKind::Memory,
        CapPerms::READ,
        memory.generation(),
        0,
    )?;
    let cap = table
        .get(cap_id)
        .map_err(|_| ObjectRegistryError::ObjectNotFound)?;

    let resolved = registry.resolve_capability(cap, CapPerms::READ)?;

    assert_eq!(resolved, memory);
    assert_eq!(
        registry.resolve_capability(cap, CapPerms::WRITE),
        Err(ObjectRegistryError::MissingPermission)
    );

    Ok(())
}

#[test]
fn object_capability_resolution_rejects_wrong_kind_and_stale_generation()
-> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<2>::new();
    let endpoint = registry.create(ObjectCreate::endpoint(object_id(2), owner(0)))?;
    let mut table = CapabilityTable::<3>::new();
    let wrong_kind = mint(
        &mut table,
        endpoint.object_id(),
        CapKind::Queue,
        CapPerms::READ,
        endpoint.generation(),
        0,
    )?;
    let stale = mint(
        &mut table,
        endpoint.object_id(),
        CapKind::Endpoint,
        CapPerms::READ,
        endpoint.generation() + 1,
        0,
    )?;

    assert_eq!(
        registry.resolve_capability(
            table
                .get(wrong_kind)
                .map_err(|_| ObjectRegistryError::ObjectNotFound)?,
            CapPerms::READ
        ),
        Err(ObjectRegistryError::WrongCapabilityKind)
    );
    assert_eq!(
        registry.resolve_capability(
            table
                .get(stale)
                .map_err(|_| ObjectRegistryError::ObjectNotFound)?,
            CapPerms::READ
        ),
        Err(ObjectRegistryError::StaleObjectGeneration)
    );

    Ok(())
}

#[test]
fn object_capability_resolution_rejects_stale_revocation_epoch() -> Result<(), ObjectRegistryError>
{
    let mut registry = ObjectRegistry::<1>::new();
    let endpoint =
        registry.create(ObjectCreate::endpoint(object_id(2), owner(0)).with_revocation_epoch(1))?;
    let mut table = CapabilityTable::<1>::new();
    let stale_epoch = mint(
        &mut table,
        endpoint.object_id(),
        CapKind::Endpoint,
        CapPerms::READ,
        endpoint.generation(),
        0,
    )?;

    assert_eq!(
        registry.resolve_capability(
            table
                .get(stale_epoch)
                .map_err(|_| ObjectRegistryError::ObjectNotFound)?,
            CapPerms::READ
        ),
        Err(ObjectRegistryError::Revoked)
    );

    Ok(())
}

#[test]
fn registry_revocation_epoch_store_invalidates_stale_capabilities()
-> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<1>::new();
    let endpoint = registry.create(ObjectCreate::endpoint(object_id(2), owner(0)))?;
    let mut table = CapabilityTable::<1>::new();
    let cap_id = mint(
        &mut table,
        endpoint.object_id(),
        CapKind::Endpoint,
        CapPerms::READ.union(CapPerms::REVOKE),
        endpoint.generation(),
        endpoint.revocation_epoch(),
    )?;
    let cap = table
        .get(cap_id)
        .map_err(|_| ObjectRegistryError::ObjectNotFound)?;

    assert_eq!(
        registry.revoke_object_live(cap, endpoint.object_id()),
        Ok(1)
    );
    assert_eq!(
        registry.resolve_capability(cap, CapPerms::READ),
        Err(ObjectRegistryError::Revoked)
    );
    assert_eq!(
        registry.revoke_object_live(cap, endpoint.object_id()),
        Err(RevocationError::AuthorityRevoked)
    );
    assert_eq!(registry.get(endpoint.object_id())?.revocation_epoch(), 1);

    Ok(())
}

#[test]
fn registry_revocation_epoch_overflow_fails_without_mutation() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<1>::new();
    let request = ObjectCreate::endpoint(object_id(2), owner(0));
    assert_eq!(
        registry.create(request.with_revocation_epoch(u64::MAX)),
        Err(ObjectRegistryError::EpochExhausted)
    );
    assert!(registry.is_empty());
    let endpoint = registry.create(request.with_revocation_epoch(u64::MAX - 1))?;
    let mut table = CapabilityTable::<1>::new();
    let initial = mint(
        &mut table,
        endpoint.object_id(),
        CapKind::Endpoint,
        CapPerms::REVOKE,
        endpoint.generation(),
        endpoint.revocation_epoch(),
    )?;
    let authority = table
        .get(initial)
        .map_err(|_| ObjectRegistryError::ObjectNotFound)?;
    assert_eq!(
        registry.revoke_object_live(authority, endpoint.object_id()),
        Ok(u64::MAX)
    );

    // Check a fresh authority at the final epoch, not just a stale token.
    let endpoint = registry.get(endpoint.object_id())?;
    let mut table = CapabilityTable::<1>::new();
    let cap_id = mint(
        &mut table,
        endpoint.object_id(),
        CapKind::Endpoint,
        CapPerms::REVOKE,
        endpoint.generation(),
        endpoint.revocation_epoch(),
    )?;
    let cap = table
        .get(cap_id)
        .map_err(|_| ObjectRegistryError::ObjectNotFound)?;

    assert_eq!(
        registry.revoke_object_live(cap, endpoint.object_id()),
        Err(RevocationError::StoreUnavailable)
    );
    assert_eq!(
        registry.get(endpoint.object_id())?.revocation_epoch(),
        u64::MAX
    );

    Ok(())
}

#[test]
fn object_capability_resolution_rejects_recycled_stale_generation()
-> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<1>::new();
    let first = registry.create(ObjectCreate::endpoint(object_id(2), owner(0)))?;
    let mut table = CapabilityTable::<1>::new();
    let stale = mint(
        &mut table,
        first.object_id(),
        CapKind::Endpoint,
        CapPerms::READ,
        first.generation(),
        0,
    )?;

    registry.delete(first.object_id())?;
    let second = registry.create(ObjectCreate::endpoint(first.object_id(), owner(0)))?;

    assert_eq!(second.generation(), first.generation() + 1);
    assert_eq!(
        registry.resolve_capability(
            table
                .get(stale)
                .map_err(|_| ObjectRegistryError::ObjectNotFound)?,
            CapPerms::READ
        ),
        Err(ObjectRegistryError::StaleObjectGeneration)
    );

    Ok(())
}

#[test]
fn object_record_debug_redacts_object_identifier() -> Result<(), ObjectRegistryError> {
    let mut registry = ObjectRegistry::<1>::new();
    let record = registry.create(ObjectCreate::memory(object_id(0xfeed_cafe), owner(0)))?;
    let rendered = format!("{record:?}");

    assert!(rendered.contains("<redacted>"));
    assert!(!rendered.contains("feed"));
    assert!(!rendered.contains("ObjectId"));

    Ok(())
}
