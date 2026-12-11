//! Every IPC command the app registers must be in the build manifest and in the window's
//! capability, and nothing may be allowed that is not registered. Reads the source files as text.

use std::collections::BTreeSet;

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let s = text.find(start).expect(start) + start.len();
    let e = s + text[s..].find(end).expect(end);
    &text[s..e]
}

#[test]
fn registered_commands_manifest_and_capability_agree() {
    let lib = include_str!("../src/lib.rs");
    let build = include_str!("../build.rs");
    let cap = include_str!("../capabilities/default.json");

    let registered: BTreeSet<String> = between(lib, "generate_handler![", "])")
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect();
    let manifest: BTreeSet<String> = between(build, "COMMANDS: &[&str] = &[", "];")
        .split('"')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect();
    let allowed: BTreeSet<String> = cap
        .split('"')
        .filter_map(|s| s.strip_prefix("allow-"))
        .map(|s| s.replace('-', "_"))
        .collect();

    assert!(registered.len() > 20, "found {} commands", registered.len());
    assert_eq!(registered, manifest, "lib.rs handlers vs build.rs COMMANDS");
    assert_eq!(
        registered, allowed,
        "lib.rs handlers vs capabilities/default.json"
    );
}
