//! The paths from the program's crate to lez-authority and to a role crate, read from its
//! manifest.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::Error;

/// The path to lez-authority from the program's crate.
pub(crate) fn krate() -> syn::Result<TokenStream2> {
    let Some((manifest, program, workspace)) = read_manifests() else {
        return Ok(quote!(::lez_authority));
    };
    let crate_name = std::env::var("CARGO_CRATE_NAME").unwrap_or_default();
    let kinds = kinds(&crate_name, &program);
    let Some(found) = candidates(&program, workspace.as_deref(), kinds) else {
        return Ok(quote!(::lez_authority));
    };
    path_to_engine(&found, &manifest)
}

/// The path to the role crate `package` from the program's crate.
pub(crate) fn role_crate(package: &str) -> syn::Result<TokenStream2> {
    let Some((manifest, program, workspace)) = read_manifests() else {
        return Ok(plain(package));
    };
    let crate_name = std::env::var("CARGO_CRATE_NAME").unwrap_or_default();
    let kinds = kinds(&crate_name, &program);
    let Some(found) = candidates(&program, workspace.as_deref(), kinds) else {
        return Ok(plain(package));
    };
    path_to_role(&found, package, own_package(&program).as_deref(), &manifest)
}

/// `::name`, the path of a crate the program names `name`.
fn plain(name: &str) -> TokenStream2 {
    let name = format_ident!("{}", name.replace('-', "_"));
    quote!(::#name)
}

/// The name of the package a manifest describes.
fn own_package(program: &str) -> Option<String> {
    let program = program.parse::<toml_edit::DocumentMut>().ok()?;
    Some(program.get("package")?.get("name")?.as_str()?.to_owned())
}

/// The path for the candidate that is `package`. With none, `::package` inside the role crate's
/// own package or when an inherited dependency went unresolved, else an error.
fn path_to_role(
    found: &Found,
    package: &str,
    own_package: Option<&str>,
    manifest: &std::path::Path,
) -> syn::Result<TokenStream2> {
    if let Some((_, key)) = found.candidates.iter().find(|(name, _)| name == package) {
        return Ok(plain(key));
    }
    // Inside the role crate, whose tests and examples do not list it as a dependency.
    if own_package == Some(package) || found.unresolved {
        return Ok(plain(package));
    }
    Err(Error::new(
        Span::call_site(),
        format!(
            "{package}'s attribute found no dependency named {package} in {}",
            manifest.display()
        ),
    ))
}

/// The dependency tables a build script links.
const BUILD_SCRIPT: &[&str] = &["build-dependencies"];

/// The dependency tables the package's other targets link.
const PACKAGE: &[&str] = &["dependencies", "dev-dependencies"];

/// The dependency tables the crate being compiled links, from its name and the package's
/// `build` key.
fn kinds(crate_name: &str, program: &str) -> &'static [&'static str] {
    let build = program
        .parse::<toml_edit::DocumentMut>()
        .ok()
        .and_then(|program| program.get("package")?.get("build").cloned());
    let script = match build
        .as_ref()
        .map(|build| (build.as_str(), build.as_bool()))
    {
        Some((Some(path), _)) => Some(path),
        Some((None, Some(false))) => None,
        _ => Some("build.rs"),
    };
    // Cargo names a build script's crate after its file, dashes as underscores.
    let stem = script.and_then(|path| std::path::Path::new(path).file_stem()?.to_str());
    match stem {
        Some(stem) if crate_name == format!("build_script_{}", stem.replace('-', "_")) => {
            BUILD_SCRIPT
        }
        _ => PACKAGE,
    }
}

/// What the lookup found among the program's dependencies.
struct Found {
    /// Each candidate's package and the key the program names it by, in the order the macros
    /// rank them.
    candidates: Vec<(String, String)>,
    /// Whether an inherited dependency is missing from the workspace root the lookup read.
    unresolved: bool,
}

/// The path for the first candidate. With none, `::lez_authority` when an inherited dependency
/// went unresolved, else the rule's error.
fn path_to_engine(found: &Found, manifest: &std::path::Path) -> syn::Result<TokenStream2> {
    let Some((package, key)) = found.candidates.first() else {
        // The root the lookup read may not be cargo's, and a renamed role crate may hide there.
        if found.unresolved {
            return Ok(quote!(::lez_authority));
        }
        return Err(Error::new(
            Span::call_site(),
            format!(
                "lez-authority's macros found no dependency named lez-authority or lez-<role>-authority in {}",
                manifest.display()
            ),
        ));
    };
    let name = format_ident!("{}", key.replace('-', "_"));
    Ok(if package == "lez-authority" {
        quote!(::#name)
    } else {
        quote!(::#name::lez_authority)
    })
}

/// The program's manifest path and text, and its workspace root's text if it has one.
fn read_manifests() -> Option<(std::path::PathBuf, String, Option<String>)> {
    let dir = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?);
    let manifest = dir.join("Cargo.toml");
    let program = std::fs::read_to_string(&manifest).ok()?;
    let named = named_root(&program)
        .and_then(|root| std::fs::read_to_string(dir.join(root).join("Cargo.toml")).ok());
    let workspace = named.or_else(|| {
        dir.ancestors().find_map(|dir| {
            let text = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
            let parsed = text.parse::<toml_edit::DocumentMut>().ok()?;
            parsed.contains_key("workspace").then_some(text)
        })
    });
    Some((manifest, program, workspace))
}

/// The workspace root a manifest names in `package.workspace`, which need not be an ancestor.
fn named_root(program: &str) -> Option<String> {
    let program = program.parse::<toml_edit::DocumentMut>().ok()?;
    Some(
        program
            .get("package")?
            .get("workspace")?
            .as_str()?
            .to_owned(),
    )
}

/// The program's dependencies of the given kinds that may lead to lez-authority, in the order
/// the macros rank them: lez-authority itself, or a role crate, which is
/// named `lez-<role>-authority` and re-exports lez-authority at its root. `None` when the
/// manifest does not parse.
fn candidates(program: &str, workspace: Option<&str>, kinds: &[&str]) -> Option<Found> {
    use toml_edit::{DocumentMut, Item, TableLike};
    let program = program.parse::<DocumentMut>().ok()?;
    let package = program
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(Item::as_str);
    // Inside lez-authority itself, whose tests and examples do not list it as a dependency.
    if package == Some("lez-authority") {
        return Some(Found {
            candidates: vec![("lez-authority".to_owned(), "lez-authority".to_owned())],
            unresolved: false,
        });
    }
    let workspace = workspace.and_then(|text| text.parse::<DocumentMut>().ok());
    let inherited = workspace
        .as_ref()
        .and_then(|root| root.get("workspace"))
        .and_then(|table| table.get("dependencies"))
        .and_then(Item::as_table_like);
    let mut owners: Vec<(&dyn TableLike, bool)> = vec![(program.as_table(), false)];
    if let Some(targets) = program.get("target").and_then(Item::as_table_like) {
        owners.extend(
            targets
                .iter()
                .filter_map(|(_, target)| Some((target.as_table_like()?, true))),
        );
    }
    let mut found: Vec<(u8, bool, String, String)> = Vec::new();
    let mut unresolved = false;
    for (owner, in_target) in owners {
        for &kind in kinds {
            let Some(table) = owner.get(kind).and_then(Item::as_table_like) else {
                continue;
            };
            for (key, dependency) in table.iter() {
                let declared = if dependency.get("workspace").and_then(Item::as_bool) == Some(true)
                {
                    // A renamed workspace dependency names its package only in the root manifest.
                    let root_entry = inherited.and_then(|root| root.get(key));
                    unresolved |= root_entry.is_none();
                    root_entry.unwrap_or(dependency)
                } else {
                    dependency
                };
                let name = declared
                    .get("package")
                    .and_then(Item::as_str)
                    .unwrap_or(key);
                if name != "lez-authority" && !is_role_crate(name) {
                    continue;
                }
                let optional = dependency.get("optional").and_then(Item::as_bool) == Some(true);
                // A crate the normal build does not link must not shadow one it does.
                let tier = match (kind, optional, in_target) {
                    ("dev-dependencies", _, _) => 3,
                    (_, true, _) => 2,
                    (_, _, true) => 1,
                    _ => 0,
                };
                found.push((
                    tier,
                    name != "lez-authority",
                    name.to_owned(),
                    key.to_owned(),
                ));
            }
        }
    }
    found.sort();
    let mut seen = std::collections::BTreeSet::new();
    let candidates = found
        .into_iter()
        .filter_map(|(_, _, package, key)| seen.insert(package.clone()).then_some((package, key)))
        .collect();
    Some(Found {
        candidates,
        unresolved,
    })
}

/// Whether a crate is named as a role crate is, `lez-<role>-authority`.
fn is_role_crate(name: &str) -> bool {
    name.strip_prefix("lez-")
        .and_then(|rest| rest.strip_suffix("-authority"))
        .is_some_and(|role| !role.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_crate_is_named_lez_role_authority() {
        for name in [
            "lez-admin-authority",
            "lez-freeze-authority",
            "lez-pause-authority",
        ] {
            assert!(is_role_crate(name), "{name}");
        }
        for name in [
            "lez-authority",
            "lez-authority-core",
            "lez--authority",
            "lez-admin",
            "admin-authority",
            "spel-admin-authority",
        ] {
            assert!(!is_role_crate(name), "{name}");
        }
    }

    /// The candidates as `package`, or `package as key` for a renamed one.
    fn listed(found: &Found) -> Vec<String> {
        found
            .candidates
            .iter()
            .map(|(package, key)| {
                if package == key {
                    package.clone()
                } else {
                    format!("{package} as {key}")
                }
            })
            .collect()
    }

    #[test]
    fn the_candidates_come_in_the_order_the_build_links_them() {
        let program = r#"
            [package]
            name = "program"

            [dependencies]
            borsh = "1"
            lez-freeze-authority = { git = "https://example.org/freeze", tag = "v0.1.0" }
            kanon = { package = "lez-kanon-authority", path = "../kanon" }
            lez-maybe-authority = { version = "0.1", optional = true }
            adm.workspace = true

            [dev-dependencies]
            lez-authority = "0.3"
            lez-admin-authority = "0.3"

            [target.'cfg(unix)'.dependencies.lez-access-authority]
            version = "0.1"

            [target.'cfg(unix)'.dev-dependencies]
            lez-test-authority = "0.1"

            [build-dependencies]
            lez-build-authority = "0.1"
        "#;
        let workspace = r#"
            [workspace]
            members = ["program"]

            [workspace.dependencies]
            adm = { package = "lez-admin-authority", path = "../admin" }
        "#;
        let found = candidates(program, Some(workspace), PACKAGE).unwrap();
        assert_eq!(
            listed(&found),
            [
                "lez-admin-authority as adm",
                "lez-freeze-authority",
                "lez-kanon-authority as kanon",
                "lez-access-authority",
                "lez-maybe-authority",
                "lez-authority",
                "lez-test-authority",
            ]
        );
        assert!(!found.unresolved);
    }

    #[test]
    fn an_inherited_dependency_is_named_by_the_workspace_root() {
        let program = "[dependencies]\nadm.workspace = true\n";
        let workspace = "[workspace.dependencies]\nadm = { package = \"lez-admin-authority\", path = \"../admin\" }\n";
        let found = candidates(program, Some(workspace), PACKAGE).unwrap();
        assert_eq!(listed(&found), ["lez-admin-authority as adm"]);
        let rootless = candidates(program, None, PACKAGE).unwrap();
        assert!(rootless.candidates.is_empty() && rootless.unresolved);
        assert!(candidates("not toml [", None, PACKAGE).is_none());
    }

    #[test]
    fn inside_the_engine_the_engine_is_the_only_candidate() {
        let engine = "[package]\nname = \"lez-authority\"\n[dependencies]\nlez-authority-macros = { path = \"macros\" }\n";
        assert_eq!(
            listed(&candidates(engine, None, PACKAGE).unwrap()),
            ["lez-authority"]
        );
    }

    #[test]
    fn a_build_script_looks_in_its_build_dependencies() {
        let program = "[package]\nname = \"program\"\n[dependencies]\nlez-freeze-authority = \"0.1\"\n[build-dependencies]\ngen = { package = \"lez-admin-authority\", version = \"0.3\" }\n";
        let listed_for = |crate_name: &str| {
            listed(&candidates(program, None, kinds(crate_name, program)).unwrap())
        };
        assert_eq!(
            listed_for("build_script_build"),
            ["lez-admin-authority as gen"]
        );
        assert_eq!(listed_for("program"), ["lez-freeze-authority"]);
    }

    #[test]
    fn a_build_script_is_named_after_its_file() {
        let default = "[package]\nname = \"program\"\n";
        let on = "[package]\nname = \"program\"\nbuild = true\n";
        let moved = "[package]\nname = \"program\"\nbuild = \"build/gen-messages.rs\"\n";
        let off = "[package]\nname = \"program\"\nbuild = false\n";
        assert_eq!(kinds("build_script_build", default), BUILD_SCRIPT);
        assert_eq!(kinds("build_script_build", on), BUILD_SCRIPT);
        assert_eq!(kinds("build_script_gen_messages", moved), BUILD_SCRIPT);
        assert_eq!(kinds("build_script_build", moved), PACKAGE);
        assert_eq!(kinds("build_script_build", off), PACKAGE);
        assert_eq!(kinds("program", default), PACKAGE);
    }

    #[test]
    fn the_engine_comes_first_within_its_tier() {
        let program = "[dependencies]\nlez-admin-authority = \"0.3\"\nlez-authority = \"0.3\"\n";
        assert_eq!(
            listed(&candidates(program, None, PACKAGE).unwrap()),
            ["lez-authority", "lez-admin-authority"]
        );
    }

    #[test]
    fn the_first_candidate_gives_the_path_and_none_gives_the_rule() {
        let path = |candidates: &[(&str, &str)], unresolved| {
            let found = Found {
                candidates: candidates
                    .iter()
                    .map(|(package, key)| (package.to_string(), key.to_string()))
                    .collect(),
                unresolved,
            };
            path_to_engine(&found, std::path::Path::new("/program/Cargo.toml"))
                .map(|path| path.to_string())
                .map_err(|error| error.to_string())
        };
        assert_eq!(
            path(
                &[
                    ("lez-admin-authority", "adm"),
                    ("lez-authority", "lez-authority")
                ],
                false
            ),
            Ok(":: adm :: lez_authority".to_owned())
        );
        assert_eq!(
            path(&[("lez-freeze-authority", "lez-freeze-authority")], false),
            Ok(":: lez_freeze_authority :: lez_authority".to_owned())
        );
        assert_eq!(
            path(&[("lez-authority", "engine")], false),
            Ok(":: engine".to_owned())
        );
        assert_eq!(path(&[], true), Ok(":: lez_authority".to_owned()));
        assert_eq!(
            path(&[("lez-freeze-authority", "lez-freeze-authority")], true),
            Ok(":: lez_freeze_authority :: lez_authority".to_owned())
        );
        assert_eq!(
            path(&[], false),
            Err("lez-authority's macros found no dependency named lez-authority or lez-<role>-authority in /program/Cargo.toml".to_owned())
        );
    }

    #[test]
    fn a_role_crate_is_found_by_its_package_under_the_key_the_program_gave_it() {
        let path = |candidates: &[(&str, &str)], unresolved, own_package| {
            let found = Found {
                candidates: candidates
                    .iter()
                    .map(|(package, key)| (package.to_string(), key.to_string()))
                    .collect(),
                unresolved,
            };
            let manifest = std::path::Path::new("/program/Cargo.toml");
            path_to_role(&found, "lez-admin-authority", own_package, manifest)
                .map(|path| path.to_string())
                .map_err(|error| error.to_string())
        };
        let engine = ("lez-authority", "lez-authority");
        assert_eq!(
            path(
                &[engine, ("lez-admin-authority", "lez-admin-authority")],
                false,
                None
            ),
            Ok(":: lez_admin_authority".to_owned())
        );
        assert_eq!(
            path(
                &[
                    ("lez-freeze-authority", "fr"),
                    ("lez-admin-authority", "adm")
                ],
                false,
                None
            ),
            Ok(":: adm".to_owned())
        );
        assert_eq!(
            path(&[engine], false, Some("lez-admin-authority")),
            Ok(":: lez_admin_authority".to_owned())
        );
        assert_eq!(
            path(&[engine], true, None),
            Ok(":: lez_admin_authority".to_owned())
        );
        assert_eq!(
            path(&[engine], false, Some("program")),
            Err("lez-admin-authority's attribute found no dependency named lez-admin-authority in /program/Cargo.toml".to_owned())
        );
    }

    #[test]
    fn a_manifest_may_name_its_workspace_root() {
        assert_eq!(
            named_root("[package]\nname = \"program\"\nworkspace = \"../root\"\n").as_deref(),
            Some("../root")
        );
        assert_eq!(named_root("[package]\nname = \"program\"\n"), None);
        assert_eq!(named_root("[package]\nedition.workspace = true\n"), None);
    }

    #[test]
    fn a_manifest_names_its_package() {
        assert_eq!(
            own_package("[package]\nname = \"lez-admin-authority\"\n").as_deref(),
            Some("lez-admin-authority")
        );
        assert_eq!(own_package("[workspace]\n"), None);
    }
}
