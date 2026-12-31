//! SculptWerks — commands and where they appear | v0.0.62 | Tuesday 22 December 2026
//!
//! Every tool is named once here, in the catalog of the Operations Bar's
//! tabs. The tabs divide the work by tier and kind (production notes §4.1,
//! §4.2, §4.4), in this order (Overwatch, Friday 13 November 2026):
//! **Modifiers** (the stack), **Sculpt** (the surface brushes, masking,
//! insertion, projection and measuring), **Detail** (subdivision levels and
//! sculpt layers) and **Volume** (the volume tools).
//! Each tab's panel holds the tab's own groups, then, pinned at its foot
//! above Operation Inputs, the [`SELECT`] group, one arrangement shared by
//! every tab. The user may rearrange the groups (`panel_layout.rs`). Where a
//! tool appears is only a matter of these lists.
//!
//! Panel layouts are numbered: layout 0 is the Select group, layout `t + 1`
//! is tab `t`'s own groups.
//!
//! A tool that works is backed by a [`Command`] ([`command`]); every other
//! tool is shown greyed, with the hover text "not available yet", until its
//! milestone builds it (production notes §3).

use std::sync::LazyLock;

use werks_brush::settings::BrushKind;

use crate::panel_layout::DefaultGroup;

/// One tool button: short label (shown when it has no icon) and full name.
pub struct ToolSlot {
    /// Up to three characters.
    pub short: &'static str,
    /// The tool's name, as in the production notes.
    pub name: &'static str,
}

/// Shorthand constructor for the static tool tables.
const fn tool(short: &'static str, name: &'static str) -> ToolSlot {
    ToolSlot { short, name }
}

/// A titled group of tool buttons.
pub struct ToolGroup {
    /// Group title.
    pub title: &'static str,
    /// Tools, in default order.
    pub tools: &'static [ToolSlot],
}

/// One Operations Bar tab and its panel's default groups.
pub struct Tab {
    /// Tab label.
    pub name: &'static str,
    /// Default groups, in order, after the Select group.
    pub groups: &'static [ToolGroup],
}

/// The Select group, at the foot of every tab's panel: Blender's select
/// tools and modes (M05), the vertex groups, Undo and Redo, in the order of
/// the suite's UI standard §3.2 (SD-SW-011, 0.0.19); the tools not built yet
/// show greyed.
pub const SELECT: ToolGroup = ToolGroup {
    title: "Select",
    tools: &[
        tool("Tw", "Tweak"),
        tool("SV", "Select Vertices"),
        tool("SE", "Select Edges"),
        tool("SF", "Select Faces"),
        tool("SBx", "Select Box"),
        tool("SLa", "Select Lasso"),
        tool("SCi", "Select Circle"),
        tool("All", "Select All"),
        tool("Non", "Select None"),
        tool("Inv", "Invert"),
        tool("SC", "Select Connected"),
        tool("Gr", "Grow"),
        tool("Sk", "Shrink"),
        tool("LpS", "Loop Select"),
        tool("RS", "Ring Select"),
        tool("SbC", "Select by Condition"),
        tool("Hi", "Hide"),
        tool("Sh", "Show"),
        tool("Grp", "Vertex Groups"),
        tool("Un", "Undo"),
        tool("Re", "Redo"),
    ],
};

/// Name of the Select group's layout in the settings.
pub const SELECT_LAYOUT: &str = "Select";

/// The Vertex Groups tab's name: its panel is the vertex group window
/// (`vgroups.rs`), not tool groups (the suite's UI standard §1.1).
pub const VERTEX_GROUPS: &str = "Vertex Groups";

/// The Operations Bar's tabs.
pub const TABS: &[Tab] = &[
    Tab {
        name: "Modifiers",
        groups: &[
            ToolGroup {
                title: "Generate",
                tools: &[
                    tool("Bo", "Boolean"),
                    tool("Ar", "Array"),
                    tool("SA", "Surface Array"),
                    tool("Mi", "Mirror"),
                    tool("Scr", "Screw"),
                ],
            },
            ToolGroup {
                title: "Deform",
                tools: &[
                    tool("SDf", "Simple Deform"),
                    tool("RB", "Ring Bend"),
                    tool("Cu", "Curve"),
                    tool("Dp", "Displace"),
                    tool("Lat", "Lattice"),
                    tool("SW", "Shrinkwrap"),
                    tool("Cs", "Cast"),
                    tool("SmM", "Smooth Modifier"),
                    tool("LS", "Laplacian Smooth"),
                    tool("CSm", "Corrective Smooth"),
                    tool("SfD", "Surface Deform"),
                    tool("Wa", "Warp"),
                    tool("Hk", "Hook"),
                ],
            },
            ToolGroup {
                title: "Normals",
                tools: &[
                    tool("WN", "Weighted Normal"),
                    tool("SbA", "Smooth by Angle"),
                    tool("NE", "Normal Edit"),
                ],
            },
        ],
    },
    Tab {
        name: "Sculpt",
        groups: &[
            ToolGroup {
                title: "Clay",
                tools: &[
                    tool("Cl", "Clay"),
                    tool("CB", "Clay Buildup"),
                    tool("CS", "Clay Strips"),
                    tool("CT", "Clay Tubes"),
                    tool("CTh", "Clay Thumb"),
                ],
            },
            ToolGroup {
                title: "Displacement",
                tools: &[
                    tool("Dr", "Draw"),
                    tool("Ly", "Layer"),
                    tool("If", "Inflate"),
                    tool("Bl", "Blob"),
                    tool("Cr", "Crease"),
                    tool("DS", "Draw Sharp"),
                    tool("Dam", "Dam Standard"),
                ],
            },
            ToolGroup {
                title: "Plane",
                tools: &[
                    tool("Fl", "Flatten"),
                    tool("Fi", "Fill"),
                    tool("Sc", "Scrape"),
                    tool("Po", "Polish"),
                    tool("MS", "Multiplane Scrape"),
                ],
            },
            ToolGroup {
                title: "Form and Move",
                tools: &[
                    tool("Gb", "Grab"),
                    tool("EG", "Elastic Grab"),
                    tool("SH", "Snake Hook"),
                    tool("Ps", "Pose"),
                    tool("Bd", "Boundary"),
                    tool("Nu", "Nudge"),
                    tool("Ro", "Rotate"),
                    tool("Tb", "Thumb"),
                ],
            },
            ToolGroup {
                title: "Smooth",
                tools: &[
                    tool("Sm", "Smooth"),
                    tool("Rx", "Relax"),
                    tool("SS", "Surface Smooth"),
                ],
            },
            ToolGroup {
                title: "Library",
                tools: &[tool("Lib", "Brush Library")],
            },
            ToolGroup {
                title: "Topology",
                tools: &[tool("DT", "Dynamic Topology")],
            },
            ToolGroup {
                title: "Symmetry",
                tools: &[
                    tool("MX", "Mirror X"),
                    tool("MY", "Mirror Y"),
                    tool("MZ", "Mirror Z"),
                    tool("Rad", "Radial Symmetry"),
                ],
            },
            ToolGroup {
                title: "Mask",
                tools: &[
                    tool("Mk", "Mask"),
                    tool("MC", "Mask From Cavity"),
                    tool("MCu", "Mask From Curvature"),
                    tool("MA", "Mask From Angle"),
                    tool("ME", "Mask Expand"),
                    tool("MCl", "Clear Mask"),
                    tool("MIv", "Invert Mask"),
                ],
            },
            ToolGroup {
                title: "Insert",
                tools: &[
                    tool("IM", "Insert Mesh"),
                    tool("CI", "Curve Insert"),
                    tool("St", "Stamp"),
                    tool("VDM", "Vector Displacement"),
                    tool("TB", "Trim Box"),
                    tool("TL", "Trim Lasso"),
                    tool("TLn", "Trim Line"),
                    tool("TP", "Trim Polyline"),
                ],
            },
            ToolGroup {
                title: "Project and Measure",
                tools: &[
                    tool("SP", "Scene Project"),
                    tool("Sw", "Shrinkwrap Mode"),
                    tool("Di", "Distance"),
                    tool("Ca", "Caliper"),
                ],
            },
            // The modify tools (production notes §2 item 18); only Graft's
            // volume half is built here (0.0.50), the rest wait on MeshForge.
            ToolGroup {
                title: "Modify",
                tools: &[tool("Gf", "Graft")],
            },
        ],
    },
    Tab {
        name: "Detail",
        groups: &[
            ToolGroup {
                title: "Levels",
                tools: &[
                    tool("Sd", "Subdivide"),
                    tool("SU", "Step Up"),
                    tool("SD", "Step Down"),
                    tool("Rp", "Reproject"),
                ],
            },
            ToolGroup {
                title: "Sculpt Layers",
                tools: &[
                    tool("NL", "New Layer"),
                    tool("Rec", "Record"),
                    tool("Mt", "Mute"),
                ],
            },
        ],
    },
    Tab {
        name: "Volume",
        groups: &[
            ToolGroup {
                title: "Add and Shape",
                tools: &[
                    tool("Bu", "Build"),
                    tool("Mu", "Muddy"),
                    tool("VC", "Voxel Clay"),
                    tool("VF", "Volume Fill"),
                    tool("Ex", "Extrude"),
                    tool("Sp", "Spikes"),
                    tool("Sn", "Snake"),
                ],
            },
            ToolGroup {
                title: "Construct",
                tools: &[
                    tool("SSw", "Spline Sweep"),
                    tool("Pr", "Primitives"),
                    tool("La", "Lathe"),
                    tool("Spl", "Split"),
                    tool("XS", "Extract Shell"),
                ],
            },
            ToolGroup {
                title: "Hollow",
                tools: &[
                    tool("Ho", "Hollow"),
                    tool("Lt", "Lattice Infill"),
                    tool("UC", "Uniformity Check"),
                ],
            },
            ToolGroup {
                title: "Convert",
                tools: &[
                    tool("StV", "Surface To Volume"),
                    tool("VtS", "Volume To Surface"),
                ],
            },
        ],
    },
    // The vertex group window, last (the suite's UI standard §1.1), then
    // the Object group under it (0.0.30, SD-SW-010).
    Tab {
        name: VERTEX_GROUPS,
        groups: &[ToolGroup {
            title: "Object",
            tools: &[
                tool("Tr", "Transform"),
                tool("SO", "Set Origin"),
                tool("3DC", "3D Cursor"),
                tool("OB", "Object Boolean"),
            ],
        }],
    },
];

/// What a working button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Left drag orbits.
    Orbit,
    /// Left drag pans.
    Pan,
    /// Left drag zooms.
    Zoom,
    /// Takes back the last change to the scene.
    Undo,
    /// Applies again the last change taken back.
    Redo,
    /// Chooses a brush (M03: Draw, Clay, Smooth, Grab), or puts it down.
    Brush(BrushKind),
    /// Turns dynamic topology on or off.
    DynamicTopology,
    /// Turns Shrinkwrap Mode on or off (0.0.44).
    ShrinkwrapMode,
    /// Turns a Trim tool on or off (0.0.45).
    Trim(crate::trim::TrimTool),
    /// Turns a measurement tool on or off (Distance, Caliper; 0.0.49).
    Measure(crate::measure::MeasureKind),
    /// Turns Insert Mesh on or off (0.0.46).
    InsertMesh,
    /// Turns Curve Insert on or off (0.0.47).
    CurveInsert,
    /// Turns mirroring across an axis's plane on or off (0 X, 1 Y, 2 Z).
    Mirror(usize),
    /// Turns radial symmetry on or off.
    Radial,
    /// Chooses Mask Expand, or puts it down.
    MaskExpand,
    /// Opens a mask from the surface in Operation Inputs.
    MaskFrom(crate::sculpt::MaskSource),
    /// Clears the mask.
    ClearMask,
    /// Inverts the mask.
    InvertMask,
    /// Opens the brush library in Operation Inputs, or closes it.
    Library,
    /// Turns a select tool on or off.
    Select(crate::select::SelectTool),
    /// What the select tools pick; turns Tweak on when no select tool is.
    SelectKind(werks_mesh::selection::Kind),
    /// Selects everything.
    SelectAll,
    /// Selects nothing.
    SelectNone,
    /// Inverts the selection.
    Invert,
    /// Opens the Vertex Groups tab.
    Groups,
    /// Opens Surface To Volume in Operation Inputs, or closes it.
    ToVolume,
    /// Makes the active volume object a surface.
    ToSurface,
    /// Turns a Construct tool on or off (0.0.18).
    Construct(crate::construct::ConstructTool),
    /// Opens Extract Shell in Operation Inputs, or closes it (0.0.18).
    ExtractShell,
    /// Opens Hollow in Operation Inputs, or closes it (0.0.24).
    Hollow,
    /// Opens Lattice Infill in Operation Inputs, or closes it (0.0.25).
    Lattice,
    /// Opens the Uniformity Check in Operation Inputs, or closes it
    /// (0.0.29).
    Uniformity,
    /// Opens Transform's values in Operation Inputs, or closes them
    /// (0.0.30).
    Transform,
    /// Opens Set Origin's choices in Operation Inputs, or closes them
    /// (0.0.30).
    SetOrigin,
    /// Opens the 3D cursor's fields and snaps in Operation Inputs, or
    /// closes them (0.0.30).
    Cursor,
    /// Opens Object Boolean in Operation Inputs, or closes it (0.0.37,
    /// M09; the Modifiers tab's Boolean is the modifier, M10).
    Boolean,
    /// Opens Graft in Operation Inputs, or closes it (volume half; 0.0.50).
    Graft,
    /// Catmull-Clark subdivides the active surface object one level and
    /// shows the new, finer level (0.0.60, M08).
    Subdivide,
    /// Shows the next finer detail level (0.0.60, M08).
    StepUp,
    /// Shows the next coarser detail level (0.0.60, M08).
    StepDown,
    /// Re-anchors the detail levels onto the current base (0.0.61, M08).
    Reproject,
    /// Adds a sculpt layer to the active object and records into it (0.0.62,
    /// M08 stage 3).
    NewLayer,
    /// Turns recording on the active sculpt layer on or off (0.0.62, M08).
    RecordLayer,
    /// Mutes or unmutes the active sculpt layer (0.0.62, M08).
    MuteLayer,
    /// Adds a modifier of this kind to the active object's stack (0.0.39,
    /// M10).
    AddModifier(werks_mesh::modifier::Kind),
}

/// The command behind a tool, if the tool works yet. Orbit, Pan and Zoom sit
/// on the Operations Bar strip, not in a panel.
pub fn command(name: &str) -> Option<Command> {
    match name {
        "Orbit" => Some(Command::Orbit),
        "Pan" => Some(Command::Pan),
        "Zoom" => Some(Command::Zoom),
        "Undo" => Some(Command::Undo),
        "Redo" => Some(Command::Redo),
        "Dynamic Topology" => Some(Command::DynamicTopology),
        "Shrinkwrap Mode" => Some(Command::ShrinkwrapMode),
        "Insert Mesh" => Some(Command::InsertMesh),
        "Curve Insert" => Some(Command::CurveInsert),
        "Mirror X" => Some(Command::Mirror(0)),
        "Mirror Y" => Some(Command::Mirror(1)),
        "Mirror Z" => Some(Command::Mirror(2)),
        "Radial Symmetry" => Some(Command::Radial),
        "Mask Expand" => Some(Command::MaskExpand),
        "Mask From Cavity" => Some(Command::MaskFrom(crate::sculpt::MaskSource::Cavity)),
        "Mask From Curvature" => Some(Command::MaskFrom(crate::sculpt::MaskSource::Curvature)),
        "Mask From Angle" => Some(Command::MaskFrom(crate::sculpt::MaskSource::Angle)),
        "Clear Mask" => Some(Command::ClearMask),
        "Invert Mask" => Some(Command::InvertMask),
        "Brush Library" => Some(Command::Library),
        "Select Vertices" => Some(Command::SelectKind(werks_mesh::selection::Kind::Vertices)),
        "Select Edges" => Some(Command::SelectKind(werks_mesh::selection::Kind::Edges)),
        "Select Faces" => Some(Command::SelectKind(werks_mesh::selection::Kind::Faces)),
        "Select All" => Some(Command::SelectAll),
        "Select None" => Some(Command::SelectNone),
        "Invert" => Some(Command::Invert),
        "Vertex Groups" => Some(Command::Groups),
        "Surface To Volume" => Some(Command::ToVolume),
        "Volume To Surface" => Some(Command::ToSurface),
        "Extract Shell" => Some(Command::ExtractShell),
        "Hollow" => Some(Command::Hollow),
        "Lattice Infill" => Some(Command::Lattice),
        "Uniformity Check" => Some(Command::Uniformity),
        "Transform" => Some(Command::Transform),
        "Set Origin" => Some(Command::SetOrigin),
        "3D Cursor" => Some(Command::Cursor),
        "Object Boolean" => Some(Command::Boolean),
        "Graft" => Some(Command::Graft),
        "Subdivide" => Some(Command::Subdivide),
        "Step Up" => Some(Command::StepUp),
        "Step Down" => Some(Command::StepDown),
        "Reproject" => Some(Command::Reproject),
        "New Layer" => Some(Command::NewLayer),
        "Record" => Some(Command::RecordLayer),
        "Mute" => Some(Command::MuteLayer),
        name if werks_mesh::modifier::Kind::of_tool(name).is_some() => {
            werks_mesh::modifier::Kind::of_tool(name).map(Command::AddModifier)
        }
        name if crate::construct::ConstructTool::of(name).is_some() => {
            crate::construct::ConstructTool::of(name).map(Command::Construct)
        }
        name if crate::trim::TrimTool::of(name).is_some() => {
            crate::trim::TrimTool::of(name).map(Command::Trim)
        }
        name if crate::measure::MeasureKind::of(name).is_some() => {
            crate::measure::MeasureKind::of(name).map(Command::Measure)
        }
        name if crate::select::SelectTool::of(name).is_some() => {
            crate::select::SelectTool::of(name).map(Command::Select)
        }
        _ => BrushKind::of(name).map(Command::Brush),
    }
}

/// Every group in the catalog: the Select group, then each tab's.
fn all_groups() -> impl Iterator<Item = &'static ToolGroup> {
    std::iter::once(&SELECT).chain(TABS.iter().flat_map(|t| t.groups))
}

/// The catalog entry for a tool name, in any group.
pub fn find_slot(name: &str) -> Option<&'static ToolSlot> {
    all_groups().flat_map(|g| g.tools).find(|s| s.name == name)
}

/// The number of panel layouts: the Select group's, then one per tab.
pub fn layout_count() -> usize {
    TABS.len() + 1
}

/// Layout `layout`'s name in the settings.
pub fn layout_name(layout: usize) -> &'static str {
    match layout {
        0 => SELECT_LAYOUT,
        n => TABS.get(n - 1).map_or("", |t| t.name),
    }
}

/// A layout's groups as titles and tool names.
type LayoutNames = Vec<(&'static str, Vec<&'static str>)>;

/// Each layout's groups as titles and tool names, built once.
static DEFAULT_NAMES: LazyLock<Vec<LayoutNames>> = LazyLock::new(|| {
    let names = |g: &ToolGroup| (g.title, g.tools.iter().map(|s| s.name).collect());
    std::iter::once(vec![names(&SELECT)])
        .chain(TABS.iter().map(|t| t.groups.iter().map(names).collect()))
        .collect()
});

/// Layout `layout`'s default groups, in the form `PanelLayout` takes.
pub fn defaults(layout: usize) -> Vec<DefaultGroup<'static>> {
    DEFAULT_NAMES.get(layout).map_or_else(Vec::new, |groups| {
        groups
            .iter()
            .map(|(title, names)| (*title, names.as_slice()))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons;

    #[test]
    fn tabs_by_tier_and_kind_then_vertex_groups() {
        let names: Vec<_> = TABS.iter().map(|t| t.name).collect();
        assert_eq!(
            names,
            ["Modifiers", "Sculpt", "Detail", "Volume", "Vertex Groups"]
        );
        let groups = |t: usize| -> Vec<_> { TABS[t].groups.iter().map(|g| g.title).collect() };
        assert_eq!(groups(0), ["Generate", "Deform", "Normals"]);
    }

    #[test]
    fn every_tool_appears_once_with_a_short_label() {
        let mut seen = Vec::new();
        let mut shorts = Vec::new();
        for slot in all_groups().flat_map(|g| g.tools) {
            assert!(!seen.contains(&slot.name), "{} twice", slot.name);
            assert!(slot.short.chars().count() <= 3, "{}", slot.name);
            assert!(!shorts.contains(&slot.short), "{} short twice", slot.short);
            seen.push(slot.name);
            shorts.push(slot.short);
        }
    }

    #[test]
    fn camera_tools_work_from_the_strip() {
        for name in ["Orbit", "Pan", "Zoom"] {
            assert!(command(name).is_some());
            assert!(find_slot(name).is_none(), "{name} is on the strip");
            assert!(icons::NAMES.contains(&name));
        }
        for name in ["Draw", "Clay", "Smooth", "Grab"] {
            assert!(matches!(command(name), Some(Command::Brush(_))), "{name}");
            assert!(find_slot(name).is_some(), "{name} is in the Sculpt panel");
        }
        // Every brush built has its button in the Sculpt panel.
        for kind in werks_brush::settings::BrushKind::ALL {
            assert!(find_slot(kind.name()).is_some(), "{}", kind.name());
            assert_eq!(command(kind.name()), Some(Command::Brush(kind)));
        }
    }

    #[test]
    fn scene_project_and_shrinkwrap_mode_work() {
        assert_eq!(
            command("Scene Project"),
            Some(Command::Brush(BrushKind::SceneProject))
        );
        assert_eq!(command("Shrinkwrap Mode"), Some(Command::ShrinkwrapMode));
    }

    #[test]
    fn insert_mesh_works() {
        assert_eq!(command("Insert Mesh"), Some(Command::InsertMesh));
        assert!(find_slot("Insert Mesh").is_some());
        assert_eq!(command("Curve Insert"), Some(Command::CurveInsert));
        assert!(find_slot("Curve Insert").is_some());
    }

    #[test]
    fn the_trim_tools_work() {
        use crate::trim::TrimTool;
        for t in TrimTool::ALL {
            assert_eq!(command(t.name()), Some(Command::Trim(t)));
            assert!(find_slot(t.name()).is_some(), "{} in the catalog", t.name());
        }
    }

    #[test]
    fn the_measure_tools_work() {
        use crate::measure::MeasureKind;
        for k in MeasureKind::ALL {
            assert_eq!(command(k.name()), Some(Command::Measure(k)));
            assert!(find_slot(k.name()).is_some(), "{} in the catalog", k.name());
        }
    }

    #[test]
    fn graft_is_a_modify_tool_on_the_sculpt_tab() {
        assert_eq!(command("Graft"), Some(Command::Graft));
        let sculpt = TABS.iter().find(|t| t.name == "Sculpt").unwrap();
        let modify = sculpt.groups.iter().find(|g| g.title == "Modify").unwrap();
        assert_eq!(
            modify.tools.iter().map(|t| t.name).collect::<Vec<_>>(),
            ["Graft"]
        );
    }

    #[test]
    fn layouts_are_select_then_the_tabs() {
        assert_eq!(layout_count(), 6);
        assert_eq!(layout_name(5), VERTEX_GROUPS);
        let object = defaults(5);
        assert_eq!(object.len(), 1);
        assert_eq!(object[0].0, "Object");
        assert_eq!(
            object[0].1,
            ["Transform", "Set Origin", "3D Cursor", "Object Boolean"]
        );
        assert_eq!(layout_name(0), "Select");
        assert_eq!(layout_name(1), "Modifiers");
        let select = defaults(0);
        assert_eq!(select.len(), 1);
        assert_eq!(select[0].0, "Select");
        assert_eq!(select[0].1.last(), Some(&"Redo"));
        assert!(defaults(layout_count()).is_empty());
    }

    #[test]
    fn the_select_group_in_the_standards_order() {
        let names: Vec<_> = SELECT.tools.iter().map(|t| t.name).collect();
        assert_eq!(
            names,
            [
                "Tweak",
                "Select Vertices",
                "Select Edges",
                "Select Faces",
                "Select Box",
                "Select Lasso",
                "Select Circle",
                "Select All",
                "Select None",
                "Invert",
                "Select Connected",
                "Grow",
                "Shrink",
                "Loop Select",
                "Ring Select",
                "Select by Condition",
                "Hide",
                "Show",
                "Vertex Groups",
                "Undo",
                "Redo"
            ]
        );
        for name in ["Select Connected", "Grow", "Hide", "Show"] {
            assert!(command(name).is_none(), "{name} is not built yet");
        }
    }
}
