use std::io;
use std::process;

fn main() {
    let secret: u32 = 1337;

    let pid = process::id();
    let address = &secret as *const u32;

    println!(" [VICTIM] PID: {}", pid);
    println!(" [VICTIM] Secret Value: {}", secret);
    println!(" [VICTIM] Secret Address: {:p}", address);
    println!("Press ENTER to exit...");

    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();

    println!("Final value: {}", secret);
}