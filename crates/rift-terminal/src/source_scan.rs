//! The crate's own sources, for the tests that hold a rule over all of them.
//! One walk and one way to leave test code out: a scan that stopped at a
//! file's first `#[cfg(test)]` skipped whatever followed a test-only helper.

/// Every `.rs` file under `src/`: its path relative to `src` (`/` on every
/// OS) and its text.
pub fn files() -> Vec<(String, String)> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut dirs = vec![src.clone()];
    let mut out = Vec::new();
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let rel = p.strip_prefix(&src).unwrap().to_string_lossy();
                out.push((rel.replace('\\', "/"), std::fs::read_to_string(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// `app.rs` and every file under `app/`.
pub fn app_files() -> Vec<(String, String)> {
    let mut all = files();
    all.retain(|(f, _)| f == "app.rs" || f.starts_with("app/"));
    all
}

/// `text` with every `#[cfg(test)]` item blanked, line numbers kept. The
/// item ends as rustfmt lays it out: at the `}` (or the `;`) on its own
/// indent.
pub fn without_tests(text: &str) -> String {
    let mut out = Vec::new();
    let mut skipping: Option<&str> = None;
    for line in text.lines() {
        let indent = &line[..line.len() - line.trim_start().len()];
        if skipping.is_none() && line.trim_start().starts_with("#[cfg(test)]") {
            skipping = Some(indent);
            out.push("");
            continue;
        }
        let Some(at) = skipping else {
            out.push(line);
            continue;
        };
        out.push("");
        let t = line.trim_end();
        let ends = t.ends_with(';') || t.ends_with('}') || t.ends_with("},");
        if indent == at && ends && !line.trim().is_empty() {
            skipping = None;
        }
    }
    out.join("\n")
}

#[test]
fn code_after_a_test_only_item_is_kept() {
    let text = "a\n#[cfg(test)]\nuse x::{\n    y,\n};\nb\n#[cfg(test)]\npub fn t(\n    q: u8,\n) -> u8 {\n    1;\n}\nc\n#[cfg(test)]\nmod tests {\n    fn d() {}\n}\n";
    let code = without_tests(text);
    let kept: Vec<_> = code.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(kept, ["a", "b", "c"]);
    assert_eq!(
        code.lines().count(),
        text.lines().count() - 1,
        "the last line is blank"
    );
}

/// A view that floats is drawn on `Scene::surface`, never on `Scene::layer`:
/// on a shared layer the text of what is under it draws over it (the toast
/// in the AI limits panel, v0.52.0). Merged layers keep their sheets only
/// through `Layer::append`.
#[test]
fn what_floats_covers_the_text_under_it() {
    // the Settings page and the file beside it are pages next to each other
    let pages = ["crate::views::viewer::render(", "settings::render("];
    for (file, text) in app_files() {
        let code = without_tests(&text);
        let lines: Vec<&str> = code.lines().map(str::trim).collect();
        for (i, line) in lines.iter().enumerate() {
            let floats = (3..=7).any(|n| line.ends_with(&format!("scene.layer({n}),")));
            assert!(
                !floats || pages.iter().any(|p| lines[i - 1].ends_with(p)),
                "{file}:{}: a floating view needs `scene.surface(…)`",
                i + 1
            );
            assert!(
                !line.contains(".quads.extend(") && !line.contains(".texts.extend("),
                "{file}:{}: merge layers with `Layer::append`",
                i + 1
            );
        }
    }
}
