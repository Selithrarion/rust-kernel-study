use wdk_sys::{IRP, NTSTATUS, PIO_STACK_LOCATION, STATUS_INVALID_PARAMETER};

/// Safely retrieves the current IRP stack location from an IRP.
///
/// Instead of using an assert, this function returns a Result so callers
/// can handle a malformed IRP gracefully.
///
/// # Safety
/// The caller must ensure that `irp` is a valid pointer.
pub unsafe fn io_get_current_irp_stack_location(
    irp: *mut IRP,
) -> Result<PIO_STACK_LOCATION, NTSTATUS> {
    unsafe {
        if (*irp).CurrentLocation > (*irp).StackCount + 1 {
            return Err(STATUS_INVALID_PARAMETER);
        }

        Ok((*irp)
            .Tail
            .Overlay
            .__bindgen_anon_2
            .__bindgen_anon_1
            .CurrentStackLocation)
    }
}