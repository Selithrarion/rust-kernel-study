#![no_std]

mod string_utils;
mod helpers;
mod wrappers;

use string_utils::OwnedUnicodeString;

extern crate alloc;

#[cfg(not(test))]
extern crate wdk_panic;

use alloc::{slice, string::String};
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU64, Ordering};
use wdk::{nt_success, println};
#[cfg(not(test))]
use wdk_alloc::WdkAllocator;
use wdk_sys::{FILE_DEVICE_UNKNOWN, FILE_DEVICE_SECURE_OPEN, DRIVER_OBJECT, NTSTATUS, PCUNICODE_STRING, PDEVICE_OBJECT, STATUS_SUCCESS};
use wdk_sys::ntddk::{IoCreateDevice, IoCreateSymbolicLink, IoDeleteDevice, IoDeleteSymbolicLink, IoGetCurrentProcess, PsGetProcessId};
use crate::wrappers::spin_lock::SpinLock;

#[cfg(not(test))]
#[global_allocator]
static GLOBAL_ALLOCATOR: WdkAllocator = WdkAllocator;

pub struct DeviceExtension {
    timer: wdk_sys::KTIMER,
    dpc: wdk_sys::KDPC,
    spin_lock: SpinLock,
    counter: u32,
}
impl DeviceExtension {
    pub fn init(&mut self) {
        unsafe {
            self.timer = MaybeUninit::zeroed().assume_init();
            self.dpc = MaybeUninit::zeroed().assume_init();
            self.spin_lock = SpinLock::new();
            self.spin_lock.init();
            self.counter = 0;
        };
    }
}
unsafe extern "C" fn dpc_callback(
    _dpc: *mut wdk_sys::KDPC,
    deferred_context: *mut core::ffi::c_void,
    _system_arg1: *mut core::ffi::c_void,
    _system_arg2: *mut core::ffi::c_void,
) {
    unsafe {
        let dev_ext = &mut *(deferred_context as *mut DeviceExtension);
        let _guard = dev_ext.spin_lock.lock_at_dpc();
        dev_ext.counter = dev_ext.counter.wrapping_add(1);
    }
}

unsafe extern "C" {
    fn my_MmCopyVirtualMemory(
        SourceProcess: wdk_sys::PEPROCESS,
        SourceAddress: *const core::ffi::c_void,
        TargetProcess: wdk_sys::PEPROCESS,
        TargetAddress: *mut core::ffi::c_void,
        BufferSize: usize,
        PreviousMode: wdk_sys::KPROCESSOR_MODE,
        ReturnSize: *mut usize,
    ) -> wdk_sys::NTSTATUS;
    fn my_PsGetCurrentProcess() -> wdk_sys::PEPROCESS;
    fn my_PsProcessType() -> wdk_sys::POBJECT_TYPE;
}

static PROTECTED_PID: AtomicU64 = AtomicU64::new(0);
static mut OB_CALLBACK_HANDLE: wdk_sys::PVOID = core::ptr::null_mut();
unsafe extern "C" fn pre_operation_callback(
    _registration_context: wdk_sys::PVOID,
    operation_information: wdk_sys::POB_PRE_OPERATION_INFORMATION,
) -> wdk_sys::OB_PREOP_CALLBACK_STATUS {
    unsafe {
        if (*operation_information).Operation == wdk_sys::OB_OPERATION_HANDLE_CREATE && (*operation_information).ObjectType == my_PsProcessType() {
            let process = (*operation_information).Object as wdk_sys::PEPROCESS;
            let pid = PsGetProcessId(process) as u64;
            let protected_pid = PROTECTED_PID.load(Ordering::SeqCst);
            if protected_pid == 0 || pid != protected_pid {
                return wdk_sys::_OB_PREOP_CALLBACK_STATUS::OB_PREOP_SUCCESS;
            }

            let requesting_process = my_PsGetCurrentProcess();
            let requesting_pid = PsGetProcessId(requesting_process);
            let is_our_process = requesting_pid as u64 == pid;
            if is_our_process {
                return wdk_sys::_OB_PREOP_CALLBACK_STATUS::OB_PREOP_SUCCESS;
            }

            // TODO: find best way to get process name
            // let requesting_image_name = get_process_image_name(requesting_process);
            // if requesting_image_name == "taskmgr.exe" || requesting_image_name == "procexp64.exe" {
            println!("[DRIVER] Access attempt to protected process PID: {}", pid);
            let params = &mut (*operation_information).Parameters.as_mut().unwrap().CreateHandleInformation;
            const MY_PROCESS_TERMINATE: u32 = 0x0001;
            if (params.DesiredAccess & MY_PROCESS_TERMINATE) == MY_PROCESS_TERMINATE {
                println!("[DRIVER] Blocking PROCESS_TERMINATE access!");
                params.DesiredAccess &= !MY_PROCESS_TERMINATE;
            }
            // }
        }
    }

    wdk_sys::_OB_PREOP_CALLBACK_STATUS::OB_PREOP_SUCCESS
}

#[unsafe(export_name = "DriverEntry")]
    pub unsafe extern "system" fn driver_entry(
    driver: &mut DRIVER_OBJECT,
    registry_path: PCUNICODE_STRING,
) -> NTSTATUS {
    println!("[DRIVER] DriverEntry");

    let mut nt_name = OwnedUnicodeString::new(r"\Device\SelithrarionDriver");
    let mut dos_name = OwnedUnicodeString::new(r"\??\SelithrarionDriver");

    let mut device_object: PDEVICE_OBJECT = core::ptr::null_mut();
    let mut status = unsafe {
        IoCreateDevice(
            driver,
            size_of::<DeviceExtension>() as u32,
            nt_name.as_mut_unicode_string(),
            FILE_DEVICE_UNKNOWN,
            FILE_DEVICE_SECURE_OPEN,
            0,
            &mut device_object,
        )
    };
    if !nt_success(status) {
        println!("[DRIVER] Failed to create device. Status: {status:X}");
        return status;
    }
    driver.DeviceObject = device_object;
    println!("[DRIVER] Device created.");

    status = unsafe {
        IoCreateSymbolicLink(dos_name.as_mut_unicode_string(), nt_name.as_mut_unicode_string())
    };
    if !nt_success(status) {
        println!("[DRIVER]: Failed to create symbolic link. Status: {status:X}");
        unsafe { IoDeleteDevice(device_object); }
        driver.DeviceObject = core::ptr::null_mut();
        return status;
    }
    println!("[DRIVER] Symbolic link created.");

    driver.MajorFunction[wdk_sys::IRP_MJ_CREATE as usize] = Some(dispatch_create_close);
    driver.MajorFunction[wdk_sys::IRP_MJ_CLOSE as usize] = Some(dispatch_create_close);
    driver.MajorFunction[wdk_sys::IRP_MJ_DEVICE_CONTROL as usize] = Some(dispatch_device_control);

    let mut callback_registration: wdk_sys::OB_CALLBACK_REGISTRATION = unsafe { core::mem::zeroed() };
    let mut registration_info: wdk_sys::OB_OPERATION_REGISTRATION = unsafe { core::mem::zeroed() };
    const ACTIVITY_MONITOR_ALTITUDE: &str = "370000";
    let altitude = OwnedUnicodeString::new(ACTIVITY_MONITOR_ALTITUDE);

    registration_info.ObjectType = unsafe { &mut my_PsProcessType() };
    registration_info.Operations = wdk_sys::OB_OPERATION_HANDLE_CREATE;
    registration_info.PreOperation = Some(pre_operation_callback);

    callback_registration.Version = wdk_sys::OB_FLT_REGISTRATION_VERSION as u16;
    callback_registration.OperationRegistrationCount = 1;
    callback_registration.OperationRegistration = &mut registration_info;
    callback_registration.RegistrationContext = core::ptr::null_mut();
    callback_registration.Altitude = altitude.as_unicode_string();

    status = unsafe {
        wdk_sys::ntddk::ObRegisterCallbacks(&mut callback_registration, &raw mut OB_CALLBACK_HANDLE)
    };
    if !nt_success(status) {
        println!("[DRIVER] Failed to register callbacks: {:X}", status);
        unsafe {
            let _ = IoDeleteSymbolicLink(dos_name.as_mut_unicode_string());
            IoDeleteDevice(device_object);
        };
        return status;
    }
    println!("[DRIVER] Object callbacks registered successfully.");

    unsafe {
        let dev_ext = &mut *((*device_object).DeviceExtension as *mut DeviceExtension);
        dev_ext.init();
        wdk_sys::ntddk::KeInitializeTimer(&mut dev_ext.timer);
        wdk_sys::ntddk::KeInitializeDpc(&mut dev_ext.dpc, Some(dpc_callback), dev_ext as *mut _ as *mut _);
        const ONE_SECOND_IN_100NS_UNITS: i64 = 10_000_000;
        let due_time = wdk_sys::LARGE_INTEGER { QuadPart: -ONE_SECOND_IN_100NS_UNITS };
        wdk_sys::ntddk::KeSetTimerEx(&mut dev_ext.timer, due_time, 5000, &mut dev_ext.dpc);
    };
    println!("[DRIVER] Timer and DPC initialized.");

    driver.DriverUnload = Some(driver_exit);

    let registry_path = String::from_utf16_lossy(unsafe {
        slice::from_raw_parts(
            (*registry_path).Buffer,
            (*registry_path).Length as usize / 2,
        )
    });
    println!("[DRIVER] Entry done. Registry Parameter Key: {registry_path}");

    STATUS_SUCCESS
}

extern "C" fn driver_exit(driver: *mut DRIVER_OBJECT) {
    println!("[DRIVER] Unloading driver...");

    let mut dos_name = OwnedUnicodeString::new(r"\??\SelithrarionDriver");

    unsafe {
        if !OB_CALLBACK_HANDLE.is_null() {
            wdk_sys::ntddk::ObUnRegisterCallbacks(OB_CALLBACK_HANDLE);
            println!("[DRIVER] Object callbacks unregistered.");
        }

        let _ = IoDeleteSymbolicLink(dos_name.as_mut_unicode_string());
        println!("[DRIVER] Symbolic link deleted.");

        (*driver).MajorFunction[wdk_sys::IRP_MJ_CREATE as usize] = None;
        (*driver).MajorFunction[wdk_sys::IRP_MJ_CLOSE as usize] = None;
        (*driver).MajorFunction[wdk_sys::IRP_MJ_DEVICE_CONTROL as usize] = None;

        if !(*driver).DeviceObject.is_null() {
            let dev_ext = &mut *((*(*driver).DeviceObject).DeviceExtension as *mut DeviceExtension);
            wdk_sys::ntddk::KeCancelTimer(&mut dev_ext.timer);
            wdk_sys::ntddk::KeFlushQueuedDpcs();
            println!("[DRIVER] Timer cancelled and DPCs flushed.");

            IoDeleteDevice((*driver).DeviceObject);
            println!("[DRIVER] Device object deleted.");
        }
    }

    println!("Driver Exit Complete!");
}

extern "C" fn dispatch_create_close(
    _device_object: *mut wdk_sys::DEVICE_OBJECT,
    irp: *mut wdk_sys::IRP
) -> NTSTATUS {
    unsafe {
        (*irp).IoStatus.__bindgen_anon_1.Status = STATUS_SUCCESS;
        (*irp).IoStatus.Information = 0;
        wdk_sys::ntddk::IofCompleteRequest(irp, wdk_sys::IO_NO_INCREMENT as i8);
    }
    STATUS_SUCCESS
}

extern "C" fn dispatch_device_control(
    _device_object: *mut wdk_sys::DEVICE_OBJECT,
    irp: *mut wdk_sys::IRP,
) -> NTSTATUS {
    let mut status = wdk_sys::STATUS_INVALID_DEVICE_REQUEST;
    let mut bytes_returned: usize = 0;

    unsafe {
        let stack_location_result = helpers::io_get_current_irp_stack_location(irp);
        let stack_location = match stack_location_result {
            Ok(location) => location,
            Err(error_status) => {
                (*irp).IoStatus.__bindgen_anon_1.Status = error_status;
                (*irp).IoStatus.Information = 0;
                wdk_sys::ntddk::IofCompleteRequest(irp, wdk_sys::IO_NO_INCREMENT as i8);
                return error_status;
            }
        };
        let ioctl_code = (*stack_location).Parameters.DeviceIoControl.IoControlCode;
        println!("[DRIVER] Received ioctl_code {}", ioctl_code);

        match ioctl_code {
            shared::IOCTL_READ_MEMORY => {
                println!("[DRIVER] Received IOCTL_READ_MEMORY");

                let buffer = (*irp).AssociatedIrp.SystemBuffer as *mut shared::ReadMemoryRequest;
                let input_length = (*stack_location).Parameters.DeviceIoControl.InputBufferLength as usize;
                if input_length >= core::mem::size_of::<shared::ReadMemoryRequest>() {
                    let request = &*buffer;
                    println!(
                        "[DRIVER] Request: PID={}, Address={:X}, Size={}",
                        request.process_id, request.address, request.size
                    );

                    let mut target_process: wdk_sys::PEPROCESS = core::ptr::null_mut();
                    status = wdk_sys::ntddk::PsLookupProcessByProcessId(request.process_id as _, &mut target_process);
                    if nt_success(status) {
                        let mut bytes_copied: usize = 0;
                        let response_buffer = (*irp).AssociatedIrp.SystemBuffer as *mut shared::ReadMemoryResponse;
                        let buffer_size = core::mem::size_of_val(&(*response_buffer).data) as u64;
                        let read_size = request.size.min(buffer_size);

                        let current_process = IoGetCurrentProcess();
                        let proc_id = PsGetProcessId(current_process);
                        println!("[DRIVER] Caller Process -> PID: {:?}", proc_id);
                        let ps_current_process = my_PsGetCurrentProcess();
                        let pc_proc_id = PsGetProcessId(ps_current_process);
                        println!("[DRIVER] PcCaller Process -> PID: {:?}", pc_proc_id);

                        status = my_MmCopyVirtualMemory(
                            target_process,
                            request.address as _,
                            my_PsGetCurrentProcess(),
                            (*response_buffer).data.as_mut_ptr() as _,
                            read_size as usize,
                            0, // wdk_sys::KPROCESSOR_MODE::KernelMode
                            &mut bytes_copied,
                        );
                        if nt_success(status) {
                            println!("[DRIVER] MmCopyVirtualMemory copied {} bytes", bytes_copied);
                            bytes_returned = bytes_copied;
                        } else {
                            println!("[DRIVER] MmCopyVirtualMemory failed with status: {status:X}");
                            bytes_returned = 0;
                        }

                        wdk_sys::ntddk::ObfDereferenceObject(target_process as _);
                    }
                    else {
                        println!("[DRIVER] PsLookupProcessByProcessId failed for PID {}. Status: {status:X}", request.process_id);
                    }
                } else {
                    status = wdk_sys::STATUS_INVALID_BUFFER_SIZE;
                }
            }
            shared::IOCTL_WRITE_MEMORY => {
                println!("[DRIVER] Received IOCTL_WRITE_MEMORY");

                let buffer = (*irp).AssociatedIrp.SystemBuffer as *mut shared::WriteMemoryRequest;
                let input_length = (*stack_location).Parameters.DeviceIoControl.InputBufferLength as usize;

                if input_length >= core::mem::size_of::<shared::WriteMemoryRequest>() {
                    let request = &*buffer;
                    println!(
                        "[DRIVER] Write Request: PID={}, Address={:X}, Value={}",
                        request.process_id, request.address, request.value
                    );

                    let mut target_process: wdk_sys::PEPROCESS = core::ptr::null_mut();
                    status = wdk_sys::ntddk::PsLookupProcessByProcessId(request.process_id as _, &mut target_process);

                    if nt_success(status) {
                        let mut bytes_copied: usize = 0;

                        status = my_MmCopyVirtualMemory(
                            my_PsGetCurrentProcess(),
                            &request.value as *const _ as _,
                            target_process,
                            request.address as _,
                            core::mem::size_of::<u32>(),
                            0, // KernelMode
                            &mut bytes_copied,
                        );

                        if nt_success(status) {
                            println!("[DRIVER] MmCopyVirtualMemory wrote {} bytes", bytes_copied);
                            bytes_returned = bytes_copied;
                        } else {
                            println!("[DRIVER] MmCopyVirtualMemory failed to write. Status: {status:X}");
                            bytes_returned = 0;
                        }

                        wdk_sys::ntddk::ObfDereferenceObject(target_process as _);
                    } else {
                        println!("[DRIVER] PsLookupProcessByProcessId failed for PID {}. Status: {status:X}", request.process_id);
                    }
                } else {
                    status = wdk_sys::STATUS_INVALID_BUFFER_SIZE;
                }
            }
            shared::IOCTL_GET_COUNTER => {
                println!("[DRIVER] Received IOCTL_GET_COUNTER");
                let device_object = (*stack_location).DeviceObject;
                let dev_ext = &mut *((*device_object).DeviceExtension as *mut DeviceExtension);

                let out_buffer_length = (*stack_location).Parameters.DeviceIoControl.OutputBufferLength;
                if out_buffer_length < size_of::<u32>() as u32 {
                    status = wdk_sys::STATUS_BUFFER_TOO_SMALL;
                } else {
                    let counter = {
                        let _guard = dev_ext.spin_lock.lock();
                        dev_ext.counter
                    };
                    println!("[DRIVER] Counter value: {}", counter);

                    let out_buffer = (*irp).AssociatedIrp.SystemBuffer as *mut u32;
                    *out_buffer = counter;

                    status = STATUS_SUCCESS;
                    bytes_returned = core::mem::size_of::<u32>();
                }
            }
            shared::IOCTL_CANCELLABLE_READ => {
                println!("[DRIVER] Received IOCTL_CANCELLABLE_READ");
                let buffer = (*irp).AssociatedIrp.SystemBuffer;
                let input_length = (*stack_location).Parameters.DeviceIoControl.InputBufferLength as usize;

                if input_length < core::mem::size_of::<shared::ReadMemoryRequest>() {
                    status = wdk_sys::STATUS_INVALID_BUFFER_SIZE;
                } else {
                    let request = &*(buffer as *const shared::ReadMemoryRequest);
                    let mut target_process: wdk_sys::PEPROCESS = core::ptr::null_mut();
                    status = wdk_sys::ntddk::PsLookupProcessByProcessId(request.process_id as _, &mut target_process);

                    if nt_success(status) {
                        let response_buffer = buffer as *mut shared::ReadMemoryResponse;
                        let mut total_bytes_copied: usize = 0;
                        let mut current_address = request.address;
                        let mut read_size = request.size;

                        // TODO: later
                        // wdk_sys::ntddk::IoSetCancelRoutine(irp, Some(my_cancel_routine));

                        while read_size > 0 {
                            println!("[DRIVER] Loop start. irp->Cancel = {}", (*irp).Cancel);
                            if (*irp).Cancel != 0 {
                                println!("[DRIVER] IRP was cancelled!");
                                status = wdk_sys::STATUS_CANCELLED;
                                total_bytes_copied = 0;
                                break;
                            }

                            const READ_CHUNK_SIZE: usize = 4;
                            let chunk_size = (read_size as usize).min(READ_CHUNK_SIZE);
                            let mut bytes_in_chunk = 0;

                            let temp_status = my_MmCopyVirtualMemory(
                                target_process,
                                current_address as _,
                                my_PsGetCurrentProcess(),
                                ((*response_buffer).data.as_mut_ptr() as *mut u8).add(total_bytes_copied) as _,
                                chunk_size,
                                0,
                                &mut bytes_in_chunk,
                            );
                            if !nt_success(temp_status) {
                                status = temp_status;
                                total_bytes_copied = 0;
                                break;
                            }

                            total_bytes_copied += bytes_in_chunk;
                            current_address += bytes_in_chunk as u64;
                            read_size -= bytes_in_chunk as u64;

                            const ONE_MILLISECOND_IN_100NS_UNITS: i64 = 10_000;
                            const DELAY_INTERVAL_MS: i64 = 100;
                            let mut interval = wdk_sys::LARGE_INTEGER { QuadPart: -(ONE_MILLISECOND_IN_100NS_UNITS * DELAY_INTERVAL_MS) };
                            const KERNEL_MODE: i8 = 0; // wdk_sys::KPROCESSOR_MODE::KernelMode
                            let _ = wdk_sys::ntddk::KeDelayExecutionThread(KERNEL_MODE, 1, &mut interval);
                        }

                        if nt_success(status) {
                            status = STATUS_SUCCESS;
                        }

                        bytes_returned = total_bytes_copied;
                        wdk_sys::ntddk::ObfDereferenceObject(target_process as _);
                    }
                }
            }
            shared::IOCTL_PROTECT_PROCESS => {
                println!("[DRIVER] Received IOCTL_PROTECT_PROCESS");
                let buffer = (*irp).AssociatedIrp.SystemBuffer as *mut shared::ProtectProcessRequest;
                let input_length = (*stack_location).Parameters.DeviceIoControl.InputBufferLength as usize;

                if input_length >= size_of::<shared::ProtectProcessRequest>() {
                    let request = &*buffer;
                    PROTECTED_PID.store(request.process_id, Ordering::SeqCst);
                    println!("[DRIVER] Now protecting PID: {}", request.process_id);
                    status = STATUS_SUCCESS;
                    bytes_returned = 0;
                } else {
                    status = wdk_sys::STATUS_INVALID_BUFFER_SIZE;
                }
            }
            _ => {
                println!("[DRIVER] Received unknown IOCTL: {}", ioctl_code);
            }
        }

        (*irp).IoStatus.__bindgen_anon_1.Status = status;
        (*irp).IoStatus.Information = bytes_returned as u64;
        wdk_sys::ntddk::IofCompleteRequest(irp, wdk_sys::IO_NO_INCREMENT as i8);
    }

    status
}