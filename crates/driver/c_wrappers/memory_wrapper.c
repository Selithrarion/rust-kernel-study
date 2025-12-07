#include <ntddk.h>

NTSTATUS my_MmCopyVirtualMemory(
    PEPROCESS SourceProcess,
    PVOID SourceAddress,
    PEPROCESS TargetProcess,
    PVOID TargetAddress,
    SIZE_T BufferSize,
    KPROCESSOR_MODE PreviousMode,
    PSIZE_T ReturnSize
) {
    return MmCopyVirtualMemory(
        SourceProcess,
        SourceAddress,
        TargetProcess,
        TargetAddress,
        BufferSize,
        PreviousMode,
        ReturnSize
    );
}

PEPROCESS my_PsGetCurrentProcess() {
    return PsGetCurrentProcess();
}

VOID my_KeAcquireSpinLock(PKSPIN_LOCK SpinLock, PKIRQL OldIrql) {
    KeAcquireSpinLock(SpinLock, OldIrql);
}

POBJECT_TYPE my_PsProcessType() {
    return *PsProcessType;
}