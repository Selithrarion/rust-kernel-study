use alloc::vec::Vec;
use wdk_sys::UNICODE_STRING;

pub struct OwnedUnicodeString {
    #[allow(dead_code)]
    data: Vec<u16>,
    unicode_string: UNICODE_STRING,
}

impl OwnedUnicodeString {
    pub fn new(s: &str) -> Self {
        let mut data: Vec<u16> = s.encode_utf16().collect();
        data.push(0);

        let unicode_string = UNICODE_STRING {
            Length: ((data.len() - 1) * core::mem::size_of::<u16>()) as u16,
            MaximumLength: (data.len() * core::mem::size_of::<u16>()) as u16,
            Buffer: data.as_ptr() as *mut u16,
        };

        Self {
            data,
            unicode_string,
        }
    }

    pub fn as_unicode_string(&self) -> UNICODE_STRING {
        self.unicode_string
    }
    pub fn as_mut_unicode_string(&mut self) -> &mut UNICODE_STRING {
        &mut self.unicode_string
    }
}