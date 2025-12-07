# rust-kernel-study

windows kernel driver development with rust  
a bit more than a hello world!!! took 3-4 days  
might return later

## learned
rust `wdk` is still kinda raw. unsafe blocks, no macros and had to write some C wrappers manually+build them. but it works :3

1.  reading/writing process memory
2.  anti-kill
3.  ioctl messaging
4.  spinlocks & atomic state management
5.  timers and dpc

TODO:
1. finish kdmapper study
2. study (take impl details) https://github.com/N10h0ggr/maldev-rs
3. study (~a book) https://github.com/chvancooten/maldev-for-dummies/tree/main
4. check out safe framework https://codentium.com/guides/windows-dev/windows-drivers-in-rust-safe-framework/
5. nice guide https://fluxsec.red/rust-windows-driver

really helped to refactor to a proper workspace + how to build C + spinlock raii https://github.com/N10h0ggr/my-dpc-driver/tree/main

### how to run

**(host):**
*   visual studio 2022 build tools + wdk + sdk
*   llvm
*   rust nightly
*   `cargo install cargo-make`

**vm:**
windows 10/11 with secure boot off
```cmd
bcdedit /set testsigning on
```

**build & deploy:**
1.  **host:** vs 2022 developer command prompt - `cargo make`
2.  **host:** copy target/debug/selithrarion_driver_package + app.exe + victim.exe to vm
3.  **vm:** install cert to "Trusted Root Certification Authorities"
4.  **vm:** install driver `sc.exe create MyDriver type=kernel binPath="C:\Users\User\Desktop\driver.sys"`.

### usage

first cmd
```cmd
./victim.exe
```
get PID and address

second cmd
```cmd
./app.exe read <PID> <ADDRESS>
./app.exe write <PID> <ADDRESS> <VALUE>
./app.exe counter
./app.exe protect <PID>
```