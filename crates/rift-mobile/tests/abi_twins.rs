//! The core's functions are spelled twice for each platform, and no compiler
//! compares the two: the C header against `ffi.rs` (iOS), the Kotlin
//! externals against `android.rs`. A name or an argument missing on one side
//! is a crash at the call.

use std::collections::BTreeMap;
use std::path::Path;

fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Each function declared after `mark` in `src`, with its argument count.
fn functions(src: &str, mark: &str, skip: usize) -> BTreeMap<String, usize> {
    src.split(mark)
        .skip(1)
        .filter_map(|rest| {
            let open = rest.find('(')?;
            let name = rest[..open].trim().trim_start_matches('*');
            let args = &rest[open + 1..open + rest[open..].find(')')?];
            let n = args
                .split(',')
                .filter(|a| !matches!(a.trim(), "" | "void"))
                .count();
            let word = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
            word.then(|| (name.to_string(), n - skip.min(n)))
        })
        .collect()
}

#[test]
fn the_c_header_declares_what_the_core_exports() {
    let header: String = read("include/rift_mobile.h")
        .split("/*")
        .map(|s| s.split_once("*/").map_or(s, |(_, code)| code))
        .flat_map(str::lines)
        .filter(|l| !l.trim_start().starts_with("//"))
        // a declaration's name follows its type: `char *rift_x(` or `bool rift_x(`
        .map(|l| l.replace('*', "").replace(" rift_", " fn rift_") + "\n")
        .collect();
    let header = functions(&header, " fn ", 0);
    let mut core = functions(&read("src/ffi.rs"), "extern \"C\" fn ", 0);
    core.extend(functions(&read("src/ffi_conn.rs"), "extern \"C\" fn ", 0));
    assert!(header.len() > 50, "{}", header.len());
    assert_eq!(header, core);
}

#[test]
fn the_kotlin_externals_are_what_the_core_exports() {
    let kotlin =
        "../../mobile-next/modules/rift-term/android/src/main/java/dev/botjaeger/rift/term";
    for (file, object, core) in [
        ("RiftCore.kt", "RiftCore", "src/android.rs"),
        ("RiftConn.kt", "RiftConn", "src/android_conn.rs"),
    ] {
        let declared = functions(&read(&format!("{kotlin}/{file}")), "external fun ", 0);
        // the JNI environment and the class come first
        let mark = format!("Java_dev_botjaeger_rift_term_{object}_");
        let exported = functions(&read(core), &mark, 2);
        assert!(declared.len() > 10, "{file}: {}", declared.len());
        assert_eq!(declared, exported, "{file}");
    }
}
