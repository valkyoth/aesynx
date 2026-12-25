use aesynx_abi::{CoreId, ObjectId};
use aesynx_cap::{
    CapKind, CapPerms, Capability, LiveAuthorityError, LiveAuthorityState, LiveAuthorityView,
    RevocationEpochStore, RevocationError, ensure_revoke_authority,
};

use crate::{KernelObject, ObjectRecord, ObjectType};

const INITIAL_OBJECT_GENERATION: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ObjectCreate {
    id: ObjectId,
    object_type: ObjectType,
    owner_core: CoreId,
    revocation_epoch: u64,
}

impl ObjectCreate {
    #[must_use]
    pub const fn new(id: ObjectId, object_type: ObjectType, owner_core: CoreId) -> Self {
        Self {
            id,
            object_type,
            owner_core,
            revocation_epoch: 0,
        }
    }

    #[must_use]
    pub const fn with_revocation_epoch(mut self, revocation_epoch: u64) -> Self {
        self.revocation_epoch = revocation_epoch;
        self
    }

    #[must_use]
    pub const fn memory(id: ObjectId, owner_core: CoreId) -> Self {
        Self::new(id, ObjectType::MemoryRegion, owner_core)
    }

    #[must_use]
    pub const fn endpoint(id: ObjectId, owner_core: CoreId) -> Self {
        Self::new(id, ObjectType::Endpoint, owner_core)
    }

    #[must_use]
    pub const fn queue(id: ObjectId, owner_core: CoreId) -> Self {
        Self::new(id, ObjectType::Queue, owner_core)
    }

    #[must_use]
    pub const fn task_placeholder(id: ObjectId, owner_core: CoreId) -> Self {
        Self::new(id, ObjectType::Task, owner_core)
    }
}

pub struct ObjectRegistry<const CAPACITY: usize> {
    slots: [Option<ObjectRecord>; CAPACITY],
    // IDs can move between slots. Live IDs are unique, so different IDs can
    // share a generation, but no new record may reuse a retired generation.
    generation_floor: u32,
}

impl<const CAPACITY: usize> ObjectRegistry<CAPACITY> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [None; CAPACITY],
            generation_floor: INITIAL_OBJECT_GENERATION,
        }
    }

    pub fn create(&mut self, request: ObjectCreate) -> Result<ObjectRecord, ObjectRegistryError> {
        validate_id(request.id)?;
        self.ensure_id_unused(request.id)?;
        // Every admitted object must allow at least one revoke and deletion.
        if self.generation_floor == u32::MAX {
            return Err(ObjectRegistryError::GenerationExhausted);
        }
        if request.revocation_epoch == u64::MAX {
            return Err(ObjectRegistryError::EpochExhausted);
        }
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.is_none())
            .ok_or(ObjectRegistryError::RegistryFull)?;
        let record = ObjectRecord::new(
            request.id,
            request.object_type,
            request.owner_core,
            self.generation_floor,
            request.revocation_epoch,
        );

        *slot = Some(record);
        Ok(record)
    }

    pub fn delete(&mut self, id: ObjectId) -> Result<ObjectRecord, ObjectRegistryError> {
        validate_id(id)?;
        let slot = self.live_slot(id)?;
        let Some(record) = self.slots[slot] else {
            return Err(ObjectRegistryError::ObjectNotFound);
        };
        let next_generation = record
            .generation()
            .checked_add(1)
            .ok_or(ObjectRegistryError::GenerationExhausted)?;

        self.generation_floor = self.generation_floor.max(next_generation);
        self.slots[slot] = None;
        Ok(record)
    }

    pub fn get(&self, id: ObjectId) -> Result<ObjectRecord, ObjectRegistryError> {
        validate_id(id)?;
        let slot = self.live_slot(id)?;
        self.slots[slot].ok_or(ObjectRegistryError::ObjectNotFound)
    }

    pub fn list(&self, out: &mut [ObjectRecord]) -> Result<usize, ObjectRegistryError> {
        let count = self.len();
        if out.len() < count {
            return Err(ObjectRegistryError::OutputTooSmall);
        }

        for (dest, record) in out.iter_mut().zip(self.slots.iter().flatten()) {
            *dest = *record;
        }

        Ok(count)
    }

    pub fn resolve_capability(
        &self,
        capability: &Capability,
        required: CapPerms,
    ) -> Result<ObjectRecord, ObjectRegistryError> {
        if !capability.allows(required) {
            return Err(ObjectRegistryError::MissingPermission);
        }
        let record = self.get(capability.object_id())?;
        if !cap_kind_matches(record, capability.kind()) {
            return Err(ObjectRegistryError::WrongCapabilityKind);
        }
        if capability.generation() != record.generation() {
            return Err(ObjectRegistryError::StaleObjectGeneration);
        }
        if !capability.matches_revocation_epoch(record.revocation_epoch()) {
            return Err(ObjectRegistryError::Revoked);
        }

        Ok(record)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        CAPACITY
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn ensure_id_unused(&self, id: ObjectId) -> Result<(), ObjectRegistryError> {
        if self
            .slots
            .iter()
            .flatten()
            .any(|record| record.object_id() == id)
        {
            return Err(ObjectRegistryError::DuplicateObject);
        }
        Ok(())
    }

    fn live_slot(&self, id: ObjectId) -> Result<usize, ObjectRegistryError> {
        self.slots
            .iter()
            .position(|slot| slot.is_some_and(|record| record.object_id() == id))
            .ok_or(ObjectRegistryError::ObjectNotFound)
    }
}

impl<const CAPACITY: usize> Default for ObjectRegistry<CAPACITY> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const CAPACITY: usize> LiveAuthorityView for ObjectRegistry<CAPACITY> {
    fn live_authority(
        &self,
        object_id: ObjectId,
    ) -> Result<LiveAuthorityState, LiveAuthorityError> {
        self.get(object_id)
            .map(|record| LiveAuthorityState::new(record.generation(), record.revocation_epoch()))
            .map_err(|_| LiveAuthorityError::ObjectNotFound)
    }
}

impl<const CAPACITY: usize> RevocationEpochStore for ObjectRegistry<CAPACITY> {
    fn revoke_object_live(
        &mut self,
        authority: &Capability,
        object_id: ObjectId,
    ) -> Result<u64, RevocationError> {
        ensure_revoke_authority(authority, object_id)?;
        let slot = self
            .live_slot(object_id)
            .map_err(|_| RevocationError::StoreUnavailable)?;
        let Some(record) = self.slots[slot] else {
            return Err(RevocationError::StoreUnavailable);
        };
        if !cap_kind_matches(record, authority.kind()) {
            return Err(RevocationError::WrongObject);
        }
        authority.validate_live(record.generation(), record.revocation_epoch())?;
        let next_epoch = record
            .revocation_epoch()
            .checked_add(1)
            .ok_or(RevocationError::StoreUnavailable)?;

        self.slots[slot] = Some(ObjectRecord::new(
            record.object_id(),
            record.object_type(),
            record.owner_core(),
            record.generation(),
            next_epoch,
        ));

        Ok(next_epoch)
    }
}

fn validate_id(id: ObjectId) -> Result<(), ObjectRegistryError> {
    if id.get() == 0 {
        return Err(ObjectRegistryError::InvalidObjectId);
    }
    Ok(())
}

fn cap_kind_matches(record: ObjectRecord, cap_kind: CapKind) -> bool {
    record.cap_kind() == cap_kind
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObjectRegistryError {
    InvalidObjectId,
    DuplicateObject,
    RegistryFull,
    ObjectNotFound,
    OutputTooSmall,
    MissingPermission,
    WrongCapabilityKind,
    StaleObjectGeneration,
    Revoked,
    /// The registry cannot admit another deletable generation. Retire it
    /// after draining existing objects; never reset the floor in place.
    GenerationExhausted,
    /// The requested initial epoch leaves no room for revocation.
    EpochExhausted,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_record_cannot_wrap_even_if_admission_was_bypassed() {
        let id = ObjectId::new(1);
        let record = ObjectRecord::new(id, ObjectType::Queue, CoreId::new(0), u32::MAX, 0);
        let mut registry = ObjectRegistry {
            slots: [Some(record)],
            generation_floor: u32::MAX,
        };
        assert_eq!(
            registry.delete(id),
            Err(ObjectRegistryError::GenerationExhausted)
        );
        assert_eq!(registry.get(id), Ok(record));
        assert_eq!(registry.generation_floor, u32::MAX);
    }

    #[test]
    fn exhausted_floor_blocks_all_new_ids_but_existing_objects_can_drain()
    -> Result<(), ObjectRegistryError> {
        let mut registry = ObjectRegistry::<2>::new();
        let older = registry.create(ObjectCreate::queue(ObjectId::new(2), CoreId::new(0)))?;
        registry.generation_floor = u32::MAX - 1;
        let request = ObjectCreate::memory(ObjectId::new(1), CoreId::new(0));
        let last = registry.create(request)?;
        assert_eq!(last.generation(), u32::MAX - 1);
        assert_eq!(registry.delete(last.object_id())?, last);
        assert_eq!(
            registry.create(request),
            Err(ObjectRegistryError::GenerationExhausted)
        );
        assert_eq!(registry.len(), 1);
        assert_eq!(registry.delete(older.object_id())?, older);
        assert_eq!(
            registry.create(ObjectCreate::endpoint(ObjectId::new(3), CoreId::new(0))),
            Err(ObjectRegistryError::GenerationExhausted)
        );
        assert!(registry.is_empty());
        assert_eq!(registry.generation_floor, u32::MAX);
        Ok(())
    }
}
