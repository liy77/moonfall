//! Compile a MoonFall module with Mikasa and link its native code with MSVC.
use mikasa_managed::{
    abi::{Const, Meta},
    cc,
};
use object::write::{Object, StandardSection, Symbol, SymbolSection};
use object::{Architecture, BinaryFormat, Endianness, SymbolFlags, SymbolKind, SymbolScope};
use std::{env, error::Error, fs, path::Path, process};

const LIBS: &str = env!(
    "MIKASA_NATIVE_LIBS",
    "Use native-link/build.ps1 to collect the runtime link dependencies."
);

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn image(code: &[u8], meta: &Meta) -> Result<Vec<u8>> {
    let offsets = std::iter::once(meta.entry)
        .chain(meta.funcs.iter().map(|(offset, _)| *offset))
        .chain(
            meta.classes
                .iter()
                .flat_map(|class| class.methods.iter().map(|(_, offset)| *offset)),
        )
        .chain(meta.consts.iter().filter_map(|v| match v {
            Const::Func(offset) => Some(*offset),
            _ => None,
        }));
    if offsets
        .into_iter()
        .any(|offset| offset as usize >= code.len())
    {
        return Err("invalid function offset in managed image".into());
    }
    let payload = serde_json::to_vec(meta)?;
    let mut data = u32::try_from(payload.len())?.to_le_bytes().to_vec();
    data.extend_from_slice(&payload);
    let mut obj = Object::new(BinaryFormat::Coff, Architecture::X86_64, Endianness::Little);
    for (name, section, kind, bytes) in [
        (
            "mikasa_image",
            StandardSection::Text,
            SymbolKind::Text,
            code,
        ),
        (
            "mikasa_metadata",
            StandardSection::ReadOnlyData,
            SymbolKind::Data,
            data.as_slice(),
        ),
    ] {
        let id = obj.section_id(section);
        let offset = obj.append_section_data(id, bytes, 16);
        obj.add_symbol(Symbol {
            name: name.as_bytes().to_vec(),
            value: offset,
            size: bytes.len() as u64,
            kind,
            scope: SymbolScope::Linkage,
            weak: false,
            section: SymbolSection::Section(id),
            flags: SymbolFlags::None,
        });
    }
    Ok(obj.write()?)
}

fn build(source: &Path, output: &Path, tests: bool, gui: bool) -> Result<()> {
    if !cfg!(all(
        target_arch = "x86_64",
        target_os = "windows",
        target_env = "msvc"
    )) {
        return Err("expected Windows x64 MSVC".into());
    }
    if output
        .extension()
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("exe"))
    {
        return Err("output must be an .exe".into());
    }
    let (code, meta) = cc::compile(source, tests)?;
    let object = image(&code, &meta)?;
    let runtime = env::current_exe()?.with_file_name("moonfall_runtime.lib");
    if !runtime.is_file() {
        return Err(format!("missing runtime: {}", runtime.display()).into());
    }
    let mut linker = find_msvc_tools::find("x86_64-pc-windows-msvc", "link.exe")
        .ok_or("MSVC x64 linker and Windows SDK required")?;
    let tmp = output.with_extension(format!("{}.obj", process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let linked = (|| -> Result<()> {
        use std::io::Write;
        file.write_all(&object)?;
        drop(file);
        let mut out = std::ffi::OsString::from("/OUT:");
        out.push(output);
        let status = linker
            .args([
                "/NOLOGO",
                "/MACHINE:X64",
                if gui {
                    "/SUBSYSTEM:WINDOWS"
                } else {
                    "/SUBSYSTEM:CONSOLE"
                },
                "/ENTRY:mainCRTStartup",
                "/OPT:REF",
                "/OPT:ICF",
                "/INCREMENTAL:NO",
                "/DYNAMICBASE",
                "/NXCOMPAT",
            ])
            .arg(out)
            .arg(&tmp)
            .arg(format!("/LIBPATH:{}", runtime.parent().unwrap().display()))
            .arg(runtime)
            .args(LIBS.split_ascii_whitespace())
            .status()?;
        if !status.success() {
            return Err(format!("MSVC linker failed: {status}").into());
        }
        Ok(())
    })();
    fs::remove_file(tmp)?;
    linked
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [cmd, source, out] if cmd == "build" || cmd == "build-tests" || cmd == "build-gui" => {
            build(
                Path::new(source),
                Path::new(out),
                cmd == "build-tests",
                cmd == "build-gui",
            )
        }
        _ => Err("usage: moonfall-link (build|build-gui|build-tests) SOURCE OUTPUT.exe".into()),
    }
}
