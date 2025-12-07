#![no_std]

use wdk_sys::{FILE_ANY_ACCESS, METHOD_BUFFERED};

pub const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

pub const IOCTL_READ_MEMORY: u32 = ctl_code(0x8000, 0x800, METHOD_BUFFERED, FILE_ANY_ACCESS);
pub const IOCTL_WRITE_MEMORY: u32 = ctl_code(0x8000, 0x801, METHOD_BUFFERED, FILE_ANY_ACCESS);
pub const IOCTL_GET_COUNTER: u32 = ctl_code(0x8000, 0x802, METHOD_BUFFERED, FILE_ANY_ACCESS);
pub const IOCTL_CANCELLABLE_READ: u32 = ctl_code(0x8000, 0x803, METHOD_BUFFERED, FILE_ANY_ACCESS);
pub const IOCTL_PROTECT_PROCESS: u32 = ctl_code(0x8000, 0x804, METHOD_BUFFERED, FILE_ANY_ACCESS);

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct ReadMemoryRequest {
    pub process_id: u64,
    pub address: u64,
    pub size: u64,
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct ReadMemoryResponse {
    pub data: [u8; 256],
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct WriteMemoryRequest {
    pub process_id: u64,
    pub address: u64,
    pub value: u32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct ProtectProcessRequest {
    pub process_id: u64,
}