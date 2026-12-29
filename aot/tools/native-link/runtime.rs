//! MSVC startup calls this entry point once. The linker supplies both symbols.
use mikasa_managed::{abi::Meta, rt};

extern "C" {
    static mikasa_image: u8;
    static mikasa_metadata: u8;
}

#[export_name = "main"]
pub extern "C" fn native_main() -> i32 {
    // The compiler emits a little-endian u32 followed by exactly that many
    // bytes in .rdata. Code and metadata are part of the same linked image.
    unsafe {
        let data = std::ptr::addr_of!(mikasa_metadata);
        let size = data.cast::<u32>().read_unaligned() as usize;
        let bytes = std::slice::from_raw_parts(data.add(4), size);
        let meta: Meta = match serde_json::from_slice(bytes) {
            Ok(value) => value,
            Err(e) => {
                eprintln!("Invalid Mikasa metadata: {e}");
                return 101;
            }
        };
        rt::run_linked(std::ptr::addr_of!(mikasa_image) as usize, meta)
    }
}
