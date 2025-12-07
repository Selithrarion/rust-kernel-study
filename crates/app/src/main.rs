
use std::env;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::IO::DeviceIoControl;

extern "system" fn ctrl_handler(_: u32) -> windows::core::BOOL {
    println!("[CLIENT] Ctrl-C detected, allowing I/O to complete with cancellation");
    windows::core::BOOL(1)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    unsafe { windows::Win32::System::Console::SetConsoleCtrlHandler(Some(ctrl_handler), true)?; }

    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: {} <read|write|counter|cancellable-read|protect> [args...]", args[0]);
        return Ok(());
    }

    let device_handle: HANDLE = unsafe {
        CreateFileW(
            w!("\\\\.\\SelithrarionDriver"),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )?
    };

    if device_handle == INVALID_HANDLE_VALUE {
        return Err("Failed to open device. Load driver?".into());
    }
    println!("Device opened successfully");

    let mode = &args[1];
    match mode.as_str() {
        "read" => {
            if args.len() != 4 {
                return Err("Usage: read <PID> <Address>".into());
            }
            let pid: u64 = args[2].parse().expect("Invalid PID");
            let address_str = args[3].strip_prefix("0x").unwrap_or(&args[3]);
            let address: u64 = u64::from_str_radix(address_str, 16).expect("Invalid Address");
            println!("[CLIENT] Targeting PID: {}, Address: {:X}", pid, address);

            let request = shared::ReadMemoryRequest { process_id: pid, address, size: 4 };
            let mut response = shared::ReadMemoryResponse { data: [0; 256] };
            let mut bytes_returned = 0;

            println!("[CLIENT] Sending IOCTL_READ_MEMORY...");
            unsafe {
                DeviceIoControl(
                    device_handle,
                    shared::IOCTL_READ_MEMORY,
                    Some(&request as *const _ as _),
                    size_of::<shared::ReadMemoryRequest>() as u32,
                    Some(&mut response as *mut _ as _),
                    size_of::<shared::ReadMemoryResponse>() as u32,
                    Some(&mut bytes_returned),
                    None,
                )?;
            }

            let value = u32::from_ne_bytes(response.data[0..4].try_into()?);
            println!("[CLIENT] SUCCESS! Read value: {}", value);
        }
        "write" => {
            if args.len() != 5 {
                return Err("Usage for write: <PID> <Address> <NewValue>".into());
            }
            let pid: u64 = args[2].parse().expect("Invalid PID");
            let address_str = args[3].strip_prefix("0x").unwrap_or(&args[3]);
            let address: u64 = u64::from_str_radix(address_str, 16).expect("Invalid Address");
            let new_value: u32 = args[4].parse().expect("Invalid NewValue");
            println!("[CLIENT] Targeting PID: {}, Address: {:X}", pid, address);

            let request = shared::WriteMemoryRequest { process_id: pid, address, value: new_value };
            let mut bytes_returned = 0;

            println!("[CLIENT] Sending IOCTL_WRITE_MEMORY with value {}...", new_value);
            unsafe {
                DeviceIoControl(
                    device_handle,
                    shared::IOCTL_WRITE_MEMORY,
                    Some(&request as *const _ as _),
                    size_of::<shared::WriteMemoryRequest>() as u32,
                    None, // no response params
                    0, // no response params
                    Some(&mut bytes_returned),
                    None,
                )?;
            }
            println!("[CLIENT] SUCCESS! Wrote {} bytes.", bytes_returned);
        }
        "counter" => {
            let mut response_counter: u32 = 0;
            let mut bytes_returned = 0;
            println!("[CLIENT] Sending IOCTL_GET_COUNTER...");

            unsafe {
                DeviceIoControl(
                    device_handle,
                    shared::IOCTL_GET_COUNTER,
                    None, // no req params
                    0, // no req params
                    Some(&mut response_counter as *mut _ as _),
                    size_of::<u32>() as u32,
                    Some(&mut bytes_returned),
                    None,
                )?;
            }

            println!("[CLIENT] SUCCESS! Counter value: {}", response_counter);
        }
        "cancellable-read" => {
            if args.len() != 5 {
                return Err("Usage for cancellable-read: <PID> <Address> <Size>".into());
            }
            let pid: u64 = args[2].parse().expect("Invalid PID");
            let address_str = args[3].strip_prefix("0x").unwrap_or(&args[3]);
            let address: u64 = u64::from_str_radix(address_str, 16).expect("Invalid Address");
            let size: u64 = args[4].parse().expect("Invalid Size");
            println!("[CLIENT] Sending IOCTL_CANCELLABLE_READ for PID: {}, Address: {:X}, Size: {}", pid, address, size);

            let request = shared::ReadMemoryRequest { process_id: pid, address, size };
            let mut buffer: shared::ReadMemoryResponse = shared::ReadMemoryResponse { data: [0; 256] };
            let mut bytes_returned = 0;

            unsafe {
                let request_ptr = &request as *const _ as *mut u8;
                let buffer_ptr = &mut buffer as *mut _ as *mut u8;
                std::ptr::copy_nonoverlapping(request_ptr, buffer_ptr, size_of::<shared::ReadMemoryRequest>());
            }

            let result = unsafe {
                DeviceIoControl(
                    device_handle,
                    shared::IOCTL_CANCELLABLE_READ,
                    Some(&mut buffer as *mut _ as _), // req
                    size_of::<shared::ReadMemoryRequest>() as u32, // req size
                    Some(&mut buffer as *mut _ as _), // res
                    size_of::<shared::ReadMemoryResponse>() as u32, // max res size
                    Some(&mut bytes_returned),
                    None,
                )
            };

            if result.is_ok() {
                println!("[CLIENT] SUCCESS! Read {} bytes.", bytes_returned);
                println!("Data: {:?}", &buffer.data[..bytes_returned as usize]);
            } else {
                let error = windows::core::Error::from_thread();
                println!("[CLIENT] FAILED! Error: {:?}", error);
            }
        }
        "protect" => {
            if args.len() != 3 {
                eprintln!("Usage for protect: {} protect <PID>", args[0]);
                return Ok(());
            }
            let pid: u64 = args[2].parse().expect("Invalid PID");

            let request = shared::ProtectProcessRequest { process_id: pid };
            let mut bytes_returned = 0;

            println!("[CLIENT] Sending IOCTL_PROTECT_PROCESS for PID {}...", pid);
            unsafe {
                DeviceIoControl(
                    device_handle,
                    shared::IOCTL_PROTECT_PROCESS,
                    Some(&request as *const _ as _),
                    core::mem::size_of::<shared::ProtectProcessRequest>() as u32,
                    None,
                    0,
                    Some(&mut bytes_returned),
                    None,
                )?;
            }
            println!("[CLIENT] SUCCESS! Process protection request sent.");
        }
        _ => {
            eprintln!("Invalid mode. Use 'read', 'write', 'counter', 'cancellable-read', 'protect.");
        }
    }

    unsafe { CloseHandle(device_handle)? };
    Ok(())
}