//! What counts as a model binary: the one list in the service.
//!
//! These are the extensions the notebook repo's ignore file lists for models
//! and prints, and the reason they need gathering at all: git ignores them, so
//! each one exists only in the working copy that made it. When the notebook's
//! ignore file gains or drops a model format, this list changes to match; the
//! notebook itself is never changed from here (#925, out of scope).
//!
//! Matching is on the final extension, case-insensitively (`Box.STL` counts).

/// Lower-case, without the dot.
pub const MODEL_EXTENSIONS: &[&str] = &[
    // Meshes
    "stl", "3mf", "obj", "ply", "amf",
    // CAD exchange and native CAD
    "step", "stp", "iges", "igs", "f3d", "f3z",
    // Sliced prints
    "gcode", "bgcode",
];

/// Whether `file_name` is a model binary by its extension.
pub fn is_model(file_name: &str) -> bool {
    match file_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => {
            let ext = ext.to_ascii_lowercase();
            MODEL_EXTENSIONS.contains(&ext.as_str())
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::is_model;

    #[test]
    fn matches_by_extension_ignoring_case() {
        assert!(is_model("box-85mm.stl"));
        assert!(is_model("Lid.STL"));
        assert!(is_model("plate.3mf"));
        assert!(is_model("hinge.step"));
        assert!(is_model("hinge.v2.gcode"));
    }

    #[test]
    fn rejects_everything_else() {
        assert!(!is_model("README.md"));
        assert!(!is_model("library.yaml"));
        assert!(!is_model("stl"));
        assert!(!is_model(".stl"));
        assert!(!is_model("box.stl.bak"));
        assert!(!is_model("photo.jpg"));
    }
}
