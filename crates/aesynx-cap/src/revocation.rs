use aesynx_abi::ObjectId;

use crate::{CapPerms, CapValidationError, Capability};

/// A store checks the authority against its own current object record and
/// increments that record's epoch as one exclusive operation. On failure it
/// must leave the record unchanged, including at `u64::MAX`.
pub trait RevocationEpochStore {
    fn revoke_object_live(
        &mut self,
        authority: &Capability,
        object_id: ObjectId,
    ) -> Result<u64, RevocationError>;
}

pub fn ensure_revoke_authority(
    authority: &Capability,
    object_id: ObjectId,
) -> Result<(), RevocationError> {
    if authority.object_id() != object_id {
        return Err(RevocationError::WrongObject);
    }

    if !authority.perms().contains(CapPerms::REVOKE) {
        return Err(RevocationError::MissingRevokePermission);
    }

    // Both the table sweep and epoch change affect the entire object.
    if authority.base().is_some() || authority.range_len().is_some() {
        return Err(RevocationError::ScopeTooNarrow);
    }

    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RevocationError {
    MissingRevokePermission,
    ScopeTooNarrow,
    StaleAuthority,
    AuthorityRevoked,
    WrongObject,
    StoreUnavailable,
}

impl From<CapValidationError> for RevocationError {
    fn from(error: CapValidationError) -> Self {
        match error {
            CapValidationError::StaleGeneration => Self::StaleAuthority,
            CapValidationError::Revoked => Self::AuthorityRevoked,
        }
    }
}

#[cfg(test)]
mod tests {
    use aesynx_abi::{ObjectId, PrincipalId};

    use crate::{
        CapKind, CapPerms, Capability, RevocationError, capability::TestCapabilitySpec,
        ensure_revoke_authority,
    };

    fn cap(object_id: ObjectId, perms: CapPerms) -> Capability {
        Capability::new_for_test(TestCapabilitySpec {
            object_id,
            base: None,
            len: None,
            perms,
            owner: PrincipalId::new(1),
            generation: 1,
            revocation_epoch: 1,
            kind: CapKind::Object,
        })
    }

    #[test]
    fn revoke_requires_revoke_permission_on_target_object() {
        let object_id = ObjectId::new(7);

        assert_eq!(
            ensure_revoke_authority(&cap(object_id, CapPerms::READ), object_id),
            Err(RevocationError::MissingRevokePermission)
        );
        assert_eq!(
            ensure_revoke_authority(&cap(ObjectId::new(8), CapPerms::REVOKE), object_id),
            Err(RevocationError::WrongObject)
        );
        assert_eq!(
            ensure_revoke_authority(&cap(object_id, CapPerms::REVOKE), object_id),
            Ok(())
        );
    }
}
