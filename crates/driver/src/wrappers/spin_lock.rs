use core::cell::UnsafeCell;
use core::ops::Deref;
use wdk_sys::{KIRQL, KSPIN_LOCK};

#[link(name = "ntoskrnl")]
unsafe extern "C" {
    pub fn KeInitializeSpinLock(lock: *mut KSPIN_LOCK);
    pub fn KeReleaseSpinLock(lock: *mut KSPIN_LOCK, old_irql: KIRQL);
    pub fn KeAcquireSpinLockAtDpcLevel(lock: *mut KSPIN_LOCK);
    pub fn KeReleaseSpinLockFromDpcLevel(lock: *mut KSPIN_LOCK);
}

unsafe extern "C" {
    /// Acquires the spin lock and raises the IRQL to DISPATCH_LEVEL.
    ///
    /// # Safety
    /// This function is unsafe as it directly manipulates the IRQL and requires
    /// that the caller is in a context where it is safe to raise the IRQL.
    pub fn my_KeAcquireSpinLock(lock: *mut KSPIN_LOCK, old_irql: *mut KIRQL);
}

pub struct SpinLock {
    lock: UnsafeCell<KSPIN_LOCK>,
}

unsafe impl Send for SpinLock {}
unsafe impl Sync for SpinLock {}

impl SpinLock {
    pub const fn new() -> Self {
        Self {
            lock: UnsafeCell::new(0 as KSPIN_LOCK),
        }
    }

    pub unsafe fn init(&self) {
        unsafe { KeInitializeSpinLock(self.lock.get()) };
    }

    /// Acquires the spin lock using KeAcquireSpinLock,
    /// which raises the IRQL to DISPATCH_LEVEL and saves the previous IRQL.
    ///
    /// # Safety
    /// Must be called in a context where it is safe to raise the IRQL.
    pub unsafe fn lock(&self) -> SpinLockGuard<'_> {
        let mut old_irql: KIRQL = 0;
        unsafe { my_KeAcquireSpinLock(self.lock.get(), &mut old_irql) };
        SpinLockGuard {
            lock: self,
            old_irql,
            level: SpinLockLevel::Dispatch,
        }
    }

    /// Acquires the spin lock when already at DISPATCH_LEVEL (DPC context).
    ///
    /// This function does not raise the IRQL.
    ///
    /// # Safety
    /// Must be called when already at DISPATCH_LEVEL (e.g., within a DPC).
    pub unsafe fn lock_at_dpc(&self) -> SpinLockGuard<'_> {
        unsafe { KeAcquireSpinLockAtDpcLevel(self.lock.get()) };
        SpinLockGuard {
            lock: self,
            old_irql: 0,
            level: SpinLockLevel::Dpc,
        }
    }
}

/// Indicates the context in which the spin lock was acquired.
pub enum SpinLockLevel {
    Dispatch,
    Dpc,
}

pub struct SpinLockGuard<'a> {
    lock: &'a SpinLock,
    old_irql: KIRQL,
    level: SpinLockLevel,
}

/// RAII guard for the spin lock. The lock is automatically released when the guard goes out of scope.
impl<'a> Drop for SpinLockGuard<'a> {
    fn drop(&mut self) {
        unsafe {
            match self.level {
                SpinLockLevel::Dispatch => {
                    KeReleaseSpinLock(self.lock.lock.get(), self.old_irql);
                }
                SpinLockLevel::Dpc => {
                    KeReleaseSpinLockFromDpcLevel(self.lock.lock.get());
                }
            }
        }
    }
}

impl<'a> Deref for SpinLockGuard<'a> {
    type Target = SpinLock;
    fn deref(&self) -> &Self::Target {
        self.lock
    }
}