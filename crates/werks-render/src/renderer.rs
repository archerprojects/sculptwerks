//! SculptWerks — GPU canvas renderer | v0.0.40 | Wednesday 2 December 2026
//!
//! Renders the scene into an offscreen texture the size of the canvas area.
//! The application shows that texture inside the egui layout, which keeps the
//! 3D pass fully under our control (MSAA, depth format, later picking passes)
//! instead of drawing inside egui's own render pass. The same offscreen path
//! serves Export Canvas Image at any size ([`CanvasRenderer::read_image`]),
//! with the selection, hover and sculpt mask left out unless
//! [`RenderStyle::overlays`] says otherwise.
//!
//! Passes and formats:
//! * 4× MSAA colour (`Rgba8UnormSrgb`), resolved to a single-sample texture.
//! * `Depth32Float` with **reversed-Z** (clear 0, compare `Greater`), matching
//!   [`Camera::view_proj`]: near-uniform depth precision from 0.001 mm detail to
//!   metre-scale scenes.
//! * Lines: the world axes. Dashed lines (the negative axes) are dashed in
//!   the fragment shader with a period of a fixed number of screen pixels.
//!
//! * Faces: the shown mesh, resident on the GPU ([`GpuMesh`]), lit from
//!   the camera, both sides alike, drawn as [`RenderStyle`] says:
//!   - **Wireframe**: the faces' edges only, every one, front and back;
//!   - **Solid**, or **Solid + Edges** with the edges over the faces;
//!   - shaded **Flat** (each face's normal from the screen derivatives of
//!     its position), **Smooth** (the uploaded corner normals, sharp at
//!     edges past the smooth angle) or **Matcap**
//!     (a clay material made in the shader from the normal as the camera
//!     sees it; no image);
//!   - **X-Ray**: faces see-through and unsorted, edges front and back.
//!
//!   Edges are drawn in the fragment shader, not as line geometry: each corner carries a barycentric coordinate, and a pixel within a
//!   pixel of an edge the triangle marks as real takes the edge colour. The
//!   vertex shader reads the points, normals, triangles and edge bits from
//!   storage buffers by the vertex index, so nothing but the packed smooth
//!   normal is stored per corner.
//!   Edges fade out where triangles are smaller than about three pixels on
//!   screen.
//! * Other objects ([`CanvasRenderer::set_others`]): the scene's shown
//!   objects other than the active one, drawn first, their colour faded
//!   toward the background (`fs_faded`); see-through, as the active one
//!   is, in X-Ray and Wireframe. They are not picked or marked.
//! * Wires ([`CanvasRenderer::set_wires`], 0.0.40): lines drawn with the
//!   mesh's depth, as the axes are: the Boolean modifier's cutters, shown
//!   as their edges.
//! * Overlay: lines drawn last, over everything and through the mesh
//!   ([`CanvasRenderer::set_overlay`]): the fault outlines.
//! * Selection: faces selected are tinted blue, the face under the cursor
//!   light blue ([`CanvasRenderer::set_marks`],
//!   [`CanvasRenderer::set_hover`]); the vertex shader reads one bit per
//!   triangle. Selected edges are drawn edge orange (#ffa000) over everything, and in
//!   Vertices mode ([`RenderStyle::elements`]) every point is drawn as a
//!   dot: black, vertex orange (#ff7a00) when selected, a 7-pixel square, light blue under the cursor
//!   ([`CanvasRenderer::set_hover_points`]). Both are drawn in the fragment
//!   shader like the edges: the vertex shader passes each triangle's three
//!   corners on screen, and a pixel near one takes the dot, so dots hide
//!   behind faces as the faces do.
//! * Weights: with [`RenderStyle::groups`], the shown vertex group's
//!   weights are drawn as Blender's Weight Paint draws them, blended across
//!   each face from its points: blue at 0 (and points not in the group),
//!   through green, to red at 1; under the selection's tint.
//! * **Face IDs** ([`CanvasRenderer::face_ids`]): the mesh drawn again
//!   into an unsigned-integer texture, each pixel holding the display
//!   triangle nearest the camera there (plus one; 0 is nothing), and read
//!   back. The canvas picks faces from it, as Blender's select buffer does.
//! * Edit wire ([`RenderStyle::wire`]): with a select tool on in Edges or
//!   Faces mode, every real edge is drawn as a thin wire, faded where faces
//!   are only a few pixels across, so there is something to aim at, as
//!   Blender's edit mode draws; selected faces are tinted strongly in Faces
//!   mode, lightly in the others, and each point's dot has a dark rim.
//! * Sculpting ([`CanvasRenderer::set_sculpt`]): the active object goes up
//!   with room to grow and is written in parts as strokes change it
//!   ([`CanvasRenderer::write_sculpt_points`],
//!   [`CanvasRenderer::write_sculpt_triangles`]); drawn as any mesh is.
//! * The sculpt mask ([`RenderStyle::mask`]): while sculpting, masked
//!   points draw darker, blended across each face, as Blender's mask does;
//!   the values go up in the weights buffer ([`CanvasRenderer::write_sculpt_mask`]).
//! * Plain display: where the GPU cannot read storage buffers in the vertex
//!   stage, or a buffer passes its size limit, the mesh is drawn Solid and
//!   Flat from ordinary vertex and index buffers, whatever the style says.

use bytemuck::{Pod, Zeroable};
use werks_geom::DVec3;
use wgpu::util::DeviceExt;

use crate::camera::Camera;
use crate::lines::{LineVertex, axes};
use crate::mesh::{GpuMesh, SculptArrays};
use werks_mesh::raw::RawMesh;
use werks_mesh::selection::Kind;

/// MSAA sample count.
pub const SAMPLE_COUNT: u32 = 4;
/// Colour format of the canvas texture.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Format of the face-ID texture.
const ID_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;
/// Depth format.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The default smooth angle, degrees: Blender's default for smoothing by
/// angle (production notes §4.8).
pub const DEFAULT_SMOOTH_ANGLE: f32 = 30.0;

/// Default canvas background: white.
pub const BACKGROUND: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// Dash period for dashed lines, in screen pixels.
const DASH_PIXELS: f64 = 14.0;

/// What of the mesh is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DrawMode {
    /// Edges only, every one.
    Wireframe,
    /// Shaded faces.
    Solid,
    /// Shaded faces with their edges.
    #[default]
    SolidEdges,
}

/// How faces are shaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shade {
    /// One shade per face.
    #[default]
    Flat,
    /// Shades blended across faces by the point normals.
    Smooth,
    /// A clay material by the normal as seen from the camera.
    Matcap,
}

/// Everything about the look of one frame that is not geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderStyle {
    /// Background colour (linear RGBA).
    pub background: [f32; 4],
    /// Whether the axes are drawn.
    pub show_axes: bool,
    /// What of the mesh is drawn.
    pub mode: DrawMode,
    /// How faces are shaded.
    pub shade: Shade,
    /// Faces see-through, edges front and back.
    pub xray: bool,
    /// The shown vertex group's weights drawn.
    pub groups: bool,
    /// The sculpt mask drawn (from the weights buffer, while sculpting).
    pub mask: bool,
    /// What the select tools pick: in Vertices mode the points are drawn.
    pub elements: Kind,
    /// A point's dot radius, in pixels.
    pub point_size: f32,
    /// Every real edge drawn as a thin wire: a select tool is on in Edges
    /// or Faces mode, so there is something to aim at, as Blender's edit
    /// mode draws.
    pub wire: bool,
    /// The selection, the hover, the sculpt mask and the overlay lines
    /// drawn; off for an exported image unless asked (SD-SW-008).
    pub overlays: bool,
}

impl Default for RenderStyle {
    fn default() -> Self {
        Self {
            background: BACKGROUND,
            show_axes: true,
            mode: DrawMode::default(),
            shade: Shade::default(),
            xray: false,
            groups: false,
            mask: false,
            elements: Kind::Faces,
            point_size: 3.0,
            wire: false,
            overlays: true,
        }
    }
}

/// The uniforms every shader reads.
const UNIFORMS: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    dash: vec4<f32>,
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    // Draw mode (0 Wireframe, 1 Solid, 2 Solid + Edges), shade (0 Flat,
    // 1 Smooth, 2 Matcap), X-Ray (1 on), weights shown (1 on).
    style: vec4<f32>,
    // The hovered face's display triangles: first, and one past the last;
    // the hovered point, or the hovered edge's two points, plus one (0 none).
    hover: vec4<u32>,
    // Select mode (0 Faces, 1 Vertices, 2 Edges), the view's width and
    // height in pixels, and a point's dot radius in pixels.
    select: vec4<f32>,
    // The canvas background (linear RGBA), that other objects fade toward.
    background: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
"#;

/// Lines, and faces for the plain display.
const SHADER: &str = r#"

struct LineOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) along: f32,
    @location(2) dashed: f32,
};

@vertex
fn vs_line(
    @location(0) p: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) along: f32,
    @location(3) dashed: f32,
) -> LineOut {
    var o: LineOut;
    o.pos = u.view_proj * vec4<f32>(p, 1.0);
    o.color = color;
    o.along = along;
    o.dashed = dashed;
    return o;
}

@fragment
fn fs_line(i: LineOut) -> @location(0) vec4<f32> {
    if (i.dashed > 0.5 && fract(i.along / u.dash.x) > 0.5) {
        discard;
    }
    return i.color;
}

struct FaceOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_face(@location(0) p: vec3<f32>) -> FaceOut {
    var o: FaceOut;
    o.pos = u.view_proj * vec4<f32>(p, 1.0);
    o.world = p;
    return o;
}

@fragment
fn fs_face(i: FaceOut) -> @location(0) vec4<f32> {
    let n = normalize(cross(dpdx(i.world), dpdy(i.world)));
    let light = abs(dot(n, u.forward.xyz));
    let base = vec3<f32>(0.72, 0.74, 0.78);
    return vec4<f32>(base * (0.3 + 0.7 * light), 1.0);
}
"#;

/// Faces for the shader-drawn display: the mesh read from storage buffers.
const MESH_SHADER: &str = r#"
@group(1) @binding(0) var<storage, read> points: array<f32>;
@group(1) @binding(1) var<storage, read> normals: array<u32>;
@group(1) @binding(2) var<storage, read> corners: array<u32>;
@group(1) @binding(3) var<storage, read> edges: array<u32>;
@group(1) @binding(4) var<storage, read> chosen: array<u32>;
@group(1) @binding(5) var<storage, read> weights: array<f32>;
@group(1) @binding(6) var<storage, read> picked: array<u32>;
@group(1) @binding(7) var<storage, read> edge_picked: array<u32>;

struct MeshOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) bary: vec3<f32>,
    @location(3) @interpolate(flat) real: u32,
    // 1 selected, 2 hovered.
    @location(4) @interpolate(flat) mark: u32,
    @location(5) weight: f32,
    // The triangle's corners on screen, in pixels: 0 and 1, then 2.
    @location(6) @interpolate(flat) c01: vec4<f32>,
    @location(7) @interpolate(flat) c2: vec2<f32>,
    // Bits 0-2 corner selected, 3-5 corner hovered, 6-8 the edge opposite
    // the corner selected, 9-11 hovered.
    @location(8) @interpolate(flat) cmark: u32,
};

@vertex
fn vs_mesh(@builtin(vertex_index) i: u32) -> MeshOut {
    let v = corners[i];
    let p = vec3<f32>(points[3u * v], points[3u * v + 1u], points[3u * v + 2u]);
    let t = i / 3u;
    let k = i % 3u;
    var o: MeshOut;
    o.pos = u.view_proj * vec4<f32>(p, 1.0);
    o.world = p;
    // The corner's smooth normal, packed on an octahedron (mesh.rs).
    let e = unpack2x16snorm(normals[i]);
    var nn = vec3<f32>(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    let fold = max(-nn.z, 0.0);
    nn.x = nn.x + select(fold, -fold, nn.x >= 0.0);
    nn.y = nn.y + select(fold, -fold, nn.y >= 0.0);
    o.normal = normalize(nn);
    o.bary = vec3<f32>(f32(k == 0u), f32(k == 1u), f32(k == 2u));
    o.real = (edges[t / 10u] >> (3u * (t % 10u))) & 7u;
    o.mark = (chosen[t / 32u] >> (t % 32u)) & 1u;
    o.weight = weights[v];
    if (t >= u.hover.x && t < u.hover.y) {
        o.mark = o.mark | 2u;
    }
    let base = t * 3u;
    var sp: array<vec2<f32>, 3>;
    var ids: array<u32, 3>;
    var cmark = ((edge_picked[t / 10u] >> (3u * (t % 10u))) & 7u) << 6u;
    for (var k = 0u; k < 3u; k = k + 1u) {
        let vk = corners[base + k];
        ids[k] = vk;
        let q = vec3<f32>(points[3u * vk], points[3u * vk + 1u], points[3u * vk + 2u]);
        let c = u.view_proj * vec4<f32>(q, 1.0);
        sp[k] = vec2<f32>(-1e9, -1e9);
        if (c.w > 0.0) {
            let n = c.xy / c.w;
            sp[k] = vec2<f32>((n.x * 0.5 + 0.5) * u.select.y, (0.5 - n.y * 0.5) * u.select.z);
        }
        if (((picked[vk / 32u] >> (vk % 32u)) & 1u) != 0u) {
            cmark = cmark | (1u << k);
        }
        if (u.hover.w == 0u && vk + 1u == u.hover.z) {
            cmark = cmark | (8u << k);
        }
    }
    if (u.hover.w != 0u) {
        for (var k = 0u; k < 3u; k = k + 1u) {
            let a = ids[(k + 1u) % 3u] + 1u;
            let b = ids[(k + 2u) % 3u] + 1u;
            let real = ((o.real >> k) & 1u) != 0u;
            if (real && ((a == u.hover.z && b == u.hover.w) || (a == u.hover.w && b == u.hover.z))) {
                cmark = cmark | (512u << k);
            }
        }
    }
    o.c01 = vec4<f32>(sp[0], sp[1]);
    o.c2 = sp[2];
    o.cmark = cmark;
    // Overlays off (an exported image): no selection or hover.
    if ((u32(u.select.x + 0.5) & 8u) != 0u) {
        o.mark = 0u;
        o.cmark = 0u;
    }
    return o;
}

struct IdOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) id: u32,
};

@vertex
fn vs_id(@builtin(vertex_index) i: u32) -> IdOut {
    let v = corners[i];
    let p = vec3<f32>(points[3u * v], points[3u * v + 1u], points[3u * v + 2u]);
    var o: IdOut;
    o.pos = u.view_proj * vec4<f32>(p, 1.0);
    o.id = i / 3u + 1u;
    return o;
}

@fragment
fn fs_id(i: IdOut) -> @location(0) u32 {
    return i.id;
}

const EDGE: vec3<f32> = vec3<f32>(0.22, 0.23, 0.25);
const BASE: vec3<f32> = vec3<f32>(0.72, 0.74, 0.78);
const CLAY: vec3<f32> = vec3<f32>(0.78, 0.73, 0.68);
// The suite's selection colours (SketchSmith 1.8.0), linear: selected
// points Blender's vertex orange #ff7a00, selected edges its edge orange
// #ffa000, selected faces tinted blue.
const SELECTED_POINT: vec3<f32> = vec3<f32>(1.0, 0.195, 0.0);
const SELECTED: vec3<f32> = vec3<f32>(1.0, 0.352, 0.0);
const SELECTED_FACE: vec3<f32> = vec3<f32>(0.20, 0.35, 0.95);
const HOVER: vec3<f32> = vec3<f32>(0.45, 0.72, 1.0);
const WIRE: vec3<f32> = vec3<f32>(0.05, 0.05, 0.06);

// Blender's weight colours: blue at 0, cyan, green at 0.5, yellow, red
// at 1.
fn weight_colour(w: f32) -> vec3<f32> {
    let x = clamp(w, 0.0, 1.0) * 4.0;
    return vec3<f32>(
        clamp(x - 2.0, 0.0, 1.0),
        clamp(min(x, 4.0 - x), 0.0, 1.0),
        clamp(2.0 - x, 0.0, 1.0),
    );
}

// The select tools' kind: 0 Faces, 1 Vertices, 2 Edges.
fn select_kind() -> u32 {
    return u32(u.select.x + 0.5) % 4u;
}

// Whether every real edge is drawn as a wire.
fn wire_on() -> bool {
    return (u32(u.select.x + 0.5) & 4u) != 0u;
}

// A face's colour with the weights, selection and hover over it.
fn marked(colour: vec3<f32>, mark: u32, weight: f32) -> vec3<f32> {
    var c = colour;
    if (u.style.w > 1.5) {
        c = colour * (1.0 - 0.7 * clamp(weight, 0.0, 1.0));
    } else if (u.style.w > 0.5) {
        c = weight_colour(max(weight, 0.0)) * (0.35 + 0.65 * length(colour) / 1.3);
        // No weight, under Zero Weights: black, as Blender's.
        if (weight < -0.5) {
            c = vec3<f32>(0.0, 0.0, 0.0);
        }
    }
    if ((mark & 1u) != 0u) {
        // Lighter in Vertices and Edges modes, so the selected points and
        // edges show over the selected faces; strong in Faces mode, so it
        // shows under the wire.
        var tint = 0.85;
        if (select_kind() != 0u) {
            tint = 0.2;
        }
        c = mix(c, SELECTED_FACE, tint);
    }
    if ((mark & 2u) != 0u) {
        c = mix(c, HOVER, 0.5);
    }
    return c;
}

// The selected and hovered edges, and in Vertices mode the points, at a
// pixel `px` pixels from each edge; alpha 0 where there are none.
fn select_overlay(i: MeshOut, px: vec3<f32>) -> vec4<f32> {
    var out = vec4<f32>(0.0);
    for (var k = 0u; k < 3u; k = k + 1u) {
        if (((i.real >> k) & 1u) == 0u) {
            continue;
        }
        let d = px[k];
        if ((i.cmark & (512u << k)) != 0u) {
            out = max(out, vec4<f32>(HOVER, clamp(2.5 - d, 0.0, 1.0)));
        } else if ((i.cmark & (64u << k)) != 0u) {
            let a = clamp(2.0 - d, 0.0, 1.0);
            if (a > out.a) {
                out = vec4<f32>(SELECTED, a);
            }
        } else if (wire_on()) {
            // Faded out where faces are only a few pixels across, so a
            // dense scan is not drawn solid with wire.
            let across = px.x + px.y + px.z;
            let fade = clamp((across - 4.0) / 8.0, 0.0, 1.0);
            let a = 0.7 * fade * clamp(1.0 - d, 0.0, 1.0);
            if (a > out.a) {
                out = vec4<f32>(WIRE, a);
            }
        }
    }
    if (select_kind() == 1u) {
        var corner: array<vec2<f32>, 3>;
        corner[0] = i.c01.xy;
        corner[1] = i.c01.zw;
        corner[2] = i.c2;
        for (var k = 0u; k < 3u; k = k + 1u) {
            var c = vec3<f32>(0.05, 0.05, 0.06);
            var r = u.select.w;
            let off = abs(i.pos.xy - corner[k]);
            var dist = length(off);
            if ((i.cmark & (8u << k)) != 0u) {
                c = HOVER;
                r = r + 1.0;
            } else if ((i.cmark & (1u << k)) != 0u) {
                // A selected point: a 7-pixel square, as SketchSmith's.
                c = SELECTED_POINT;
                r = 3.5;
                dist = max(off.x, off.y);
            }
            // A dark rim round each dot, so a selected dot shows on a
            // selected face.
            let rim = clamp(r + 1.5 - dist, 0.0, 1.0);
            let a = clamp(r + 0.5 - dist, 0.0, 1.0);
            // Over the weights, a selected point is ringed, so its weight
            // still shows (the suite's Vertex Groups tab, 0.0.17).
            let ringed = u.style.w > 0.5 && (i.cmark & (1u << k)) != 0u && (i.cmark & (8u << k)) == 0u;
            if (ringed) {
                let ring = a * clamp(dist - (r - 2.0), 0.0, 1.0);
                if (ring > 0.0) {
                    out = vec4<f32>(mix(out.rgb, c, ring), max(out.a, ring));
                }
            } else if (rim > 0.0) {
                out = vec4<f32>(mix(WIRE, c, a), max(out.a, rim));
            }
        }
    }
    return out;
}

// A clay look from the normal as the camera sees it: soft light from
// above left, a highlight and a rim.
fn matcap(n: vec3<f32>) -> vec3<f32> {
    var v = vec3<f32>(dot(n, u.right.xyz), dot(n, u.up.xyz), -dot(n, u.forward.xyz));
    if (v.z < 0.0) {
        v = -v;
    }
    let key = normalize(vec3<f32>(-0.45, 0.55, 0.7));
    let diffuse = 0.25 + 0.75 * max(dot(v, key), 0.0);
    let shine = pow(max(dot(v, normalize(key + vec3<f32>(0.0, 0.0, 1.0))), 0.0), 40.0);
    let rim = pow(1.0 - v.z, 3.0);
    return CLAY * diffuse + vec3<f32>(0.35 * shine) + vec3<f32>(0.18 * rim);
}

@fragment
fn fs_mesh(i: MeshOut) -> @location(0) vec4<f32> {
    return shade_mesh(i);
}

// Another object than the active one: faded toward the background.
@fragment
fn fs_faded(i: MeshOut) -> @location(0) vec4<f32> {
    let c = shade_mesh(i);
    return vec4<f32>(mix(c.rgb, u.background.rgb, 0.55), c.a);
}

fn shade_mesh(i: MeshOut) -> vec4<f32> {
    // Derivatives first, while every pixel of the quad takes this path.
    let w = max(fwidth(i.bary), vec3<f32>(1e-6));
    let flat_n = normalize(cross(dpdx(i.world), dpdy(i.world)));
    // Distance to each edge in pixels; the nearest real one counts.
    let px = i.bary / w;
    var d = 1e9;
    if ((i.real & 1u) != 0u) { d = min(d, px.x); }
    if ((i.real & 2u) != 0u) { d = min(d, px.y); }
    if ((i.real & 4u) != 0u) { d = min(d, px.z); }
    // The triangle's smallest height on screen, in pixels.
    let size = 1.0 / max(w.x, max(w.y, w.z));
    var line = clamp(1.5 - d, 0.0, 1.0) * smoothstep(2.0, 4.0, size);
    let mode = u32(u.style.x + 0.5);
    let shade = u32(u.style.y + 0.5);
    let xray = u.style.z > 0.5;
    let over = select_overlay(i, px);
    if (mode == 0u) {
        if (line < 0.01 && over.a < 0.01) {
            discard;
        }
        return vec4<f32>(mix(marked(EDGE, i.mark, i.weight), over.rgb, over.a), max(line, over.a));
    }
    var n = flat_n;
    if (shade != 0u && dot(i.normal, i.normal) > 0.25) {
        n = normalize(i.normal);
    }
    var colour: vec3<f32>;
    if (shade == 2u) {
        colour = matcap(n);
    } else {
        colour = BASE * (0.3 + 0.7 * abs(dot(n, u.forward.xyz)));
    }
    colour = marked(colour, i.mark, i.weight);
    if (mode == 1u) {
        line = 0.0;
    }
    var alpha = 1.0;
    if (xray) {
        alpha = max(mix(0.3, 1.0, line), over.a);
    }
    return vec4<f32>(mix(mix(colour, EDGE, line), over.rgb, over.a), alpha);
}
"#;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    dash: [f32; 4],
    /// The camera's view direction (xyz), for lighting.
    forward: [f32; 4],
    /// The camera's right and up directions (xyz), for the matcap.
    right: [f32; 4],
    /// See [`Self::right`].
    up: [f32; 4],
    /// Draw mode, shade and X-Ray, as the shader numbers them.
    style: [f32; 4],
    /// The hovered face's display triangles: first, one past the last;
    /// the hovered point or edge's points, uploaded index plus one.
    hover: [u32; 4],
    /// Select mode, view width and height, dot radius.
    select: [f32; 4],
    /// The canvas background, that objects other than the active fade to.
    background: [f32; 4],
}

#[derive(Default)]
struct GpuBuffer {
    buffer: Option<wgpu::Buffer>,
    count: u32,
}

impl GpuBuffer {
    fn upload<T: Pod>(&mut self, device: &wgpu::Device, label: &str, data: &[T]) {
        self.count = data.len() as u32;
        self.buffer = (!data.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(data),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
    }
}

struct Targets {
    size: (u32, u32),
    msaa_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    resolve_view: wgpu::TextureView,
    /// The resolved colour, copied out for an exported image.
    resolve: wgpu::Texture,
}

impl Targets {
    fn new(device: &wgpu::Device, (width, height): (u32, u32)) -> Self {
        let texture = |label: &str, format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let resolve = texture(
            "canvas colour",
            COLOR_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        Self {
            size: (width, height),
            msaa_view: view(&texture(
                "canvas msaa",
                COLOR_FORMAT,
                SAMPLE_COUNT,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )),
            depth_view: view(&texture(
                "canvas depth",
                DEPTH_FORMAT,
                SAMPLE_COUNT,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )),
            resolve_view: view(&resolve),
            resolve,
        }
    }
}

/// The shader-drawn display's pipelines and the layout of its mesh
/// buffers.
struct FullPipelines {
    layout: wgpu::BindGroupLayout,
    /// Faces that hide what is behind them.
    opaque: wgpu::RenderPipeline,
    /// See-through faces and the wireframe: blended, no depth written.
    blended: wgpu::RenderPipeline,
    /// Face IDs into an unsigned-integer texture.
    ids: wgpu::RenderPipeline,
    /// Objects other than the active one, faded toward the background.
    faded: wgpu::RenderPipeline,
}

/// The 3D canvas renderer.
pub struct CanvasRenderer {
    line_pipeline: wgpu::RenderPipeline,
    /// Lines drawn over everything, through the mesh.
    overlay_pipeline: wgpu::RenderPipeline,
    face_pipeline: wgpu::RenderPipeline,
    /// The shader-drawn display, where the GPU allows it.
    full: Option<FullPipelines>,
    /// The shown mesh, if any.
    mesh: Option<GpuMesh>,
    /// The shown mesh's buffers for the shader-drawn display.
    mesh_group: Option<wgpu::BindGroup>,
    /// The scene's other shown objects, drawn faded, each with its buffers
    /// for the shader-drawn display.
    others: Vec<(GpuMesh, Option<wgpu::BindGroup>)>,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    targets: Option<Targets>,
    axes: GpuBuffer,
    /// The overlay's lines.
    overlay: GpuBuffer,
    /// The wires' lines (0.0.40).
    wires: GpuBuffer,
    /// Render origin: subtracted in `f64` before positions become `f32`.
    origin: DVec3,
    /// The smooth angle, degrees: the normals uploaded blend faces within
    /// it ([`CanvasRenderer::set_smooth_angle`]).
    smooth_angle: f32,
    /// The hovered face's display triangles, first and one past the last.
    hover: (u32, u32),
    /// The hovered point, or the hovered edge's two points, by mesh index.
    hover_points: (Option<u32>, Option<u32>),
}

/// What [`CanvasRenderer::render`] produced.
pub struct RenderOutput<'a> {
    /// The rendered, resolved colour texture.
    pub view: &'a wgpu::TextureView,
    /// `true` if the texture was (re)created this frame, so any handle the UI
    /// holds to the previous texture must be updated.
    pub recreated: bool,
}

impl CanvasRenderer {
    /// Creates the pipelines and uploads the axes. `full` says the GPU can
    /// read storage buffers in the vertex stage (the shader-drawn display);
    /// without it every mesh has the plain display.
    pub fn new(device: &wgpu::Device, full: bool) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("canvas shader"),
            source: wgpu::ShaderSource::Wgsl(format!("{UNIFORMS}{SHADER}").into()),
        });
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("canvas uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("canvas uniforms layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("canvas uniforms"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("canvas pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let line_attrs =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32, 3 => Float32];
        let lines = |label, compare| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_line"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<LineVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &line_attrs,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::LineList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(compare == wgpu::CompareFunction::Greater),
                    depth_compare: Some(compare),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLE_COUNT,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_line"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let line_pipeline = lines("lines", wgpu::CompareFunction::Greater);
        // Fault outlines show through the mesh, and write no depth.
        let overlay_pipeline = lines("overlay", wgpu::CompareFunction::Always);

        let face_attrs = wgpu::vertex_attr_array![0 => Float32x3];
        let face_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("faces"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_face"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<[f32; 3]>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &face_attrs,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLE_COUNT,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_face"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let full = full.then(|| full_pipelines(device, &layout));
        let origin = DVec3::ZERO;
        let mut axes_buffer = GpuBuffer::default();
        axes_buffer.upload(device, "axes", &axes(origin));
        Self {
            line_pipeline,
            overlay_pipeline,
            face_pipeline,
            full,
            mesh: None,
            mesh_group: None,
            others: Vec::new(),
            smooth_angle: DEFAULT_SMOOTH_ANGLE,
            uniform_buffer,
            bind_group,
            targets: None,
            axes: axes_buffer,
            overlay: GpuBuffer::default(),
            wires: GpuBuffer::default(),
            origin,
            hover: (0, 0),
            hover_points: (None, None),
        }
    }

    /// The overlay's lines, two vertices each, positions relative to the
    /// render origin (`lines::rel`); empty for none. Uploaded once.
    pub fn set_overlay(&mut self, device: &wgpu::Device, lines: &[LineVertex]) {
        self.overlay.upload(device, "overlay", lines);
    }

    /// The wires' lines, two vertices each, positions relative to the
    /// render origin (`lines::rel`), drawn with depth; empty for none.
    pub fn set_wires(&mut self, device: &wgpu::Device, lines: &[LineVertex]) {
        self.wires.upload(device, "wires", lines);
    }

    /// Sets the smooth angle, degrees, for meshes uploaded from now on;
    /// `true` if it changed, when the caller sends the meshes again.
    pub fn set_smooth_angle(&mut self, degrees: f32) -> bool {
        let changed = self.smooth_angle != degrees;
        self.smooth_angle = degrees;
        changed
    }

    /// The render origin positions are made relative to.
    pub fn origin(&self) -> DVec3 {
        self.origin
    }

    /// Shows `mesh` (uploading it once), or nothing with `None`. A mesh with
    /// faces removed by edits is packed first.
    pub fn set_mesh(&mut self, device: &wgpu::Device, mesh: Option<&RawMesh>) {
        let packed;
        let mut from = None;
        let mesh_points = mesh.map_or(0, RawMesh::vertex_count);
        let mesh = match mesh {
            Some(m) if m.live_face_count() != m.face_count() => {
                packed = m.compacted();
                from = Some(m.packed_points());
                Some(&packed)
            }
            other => other,
        };
        let max = device.limits().max_storage_buffer_binding_size;
        let full = self.full.is_some();
        let angle = self.smooth_angle;
        self.mesh = mesh.and_then(|m| GpuMesh::upload(device, m, self.origin, full, max, angle));
        if let Some(m) = &mut self.mesh {
            m.to = from.as_ref().map(|from: &Vec<u32>| {
                let mut to = vec![u32::MAX; mesh_points];
                for (i, &p) in from.iter().enumerate() {
                    to[p as usize] = i as u32;
                }
                to
            });
            m.from = from;
        }
        self.mesh_group = match (&self.full, &self.mesh) {
            (Some(p), Some(m)) => bind_mesh(device, p, m),
            _ => None,
        };
    }

    /// Shows a mesh being sculpted in place of the active one, uploaded
    /// with room to grow (`GpuMesh::writable`).
    pub fn set_sculpt(&mut self, device: &wgpu::Device, arrays: &SculptArrays) {
        let max = device.limits().max_storage_buffer_binding_size;
        let full = self.full.is_some();
        self.mesh = GpuMesh::writable(device, arrays, self.origin, full, max);
        self.mesh_group = match (&self.full, &self.mesh) {
            (Some(p), Some(m)) => bind_mesh(device, p, m),
            _ => None,
        };
    }

    /// Writes points (mm) of the mesh being sculpted from `first` on.
    pub fn write_sculpt_points(&self, queue: &wgpu::Queue, first: usize, points: &[[f32; 3]]) {
        if let Some(m) = &self.mesh {
            m.write_points(queue, first, points, self.origin);
        }
    }

    /// Writes mask values of the mesh being sculpted, points from `first`
    /// on.
    pub fn write_sculpt_mask(&self, queue: &wgpu::Queue, first: usize, mask: &[f32]) {
        if let Some(m) = &self.mesh {
            m.write_mask(queue, first, mask);
        }
    }

    /// Writes triangle slots of the mesh being sculpted from `first` on:
    /// their corners and edge bits when given, and their normals.
    pub fn write_sculpt_triangles(
        &self,
        queue: &wgpu::Queue,
        first: usize,
        corners: Option<(&[u32], &[u32])>,
        normals: &[u32],
    ) {
        if let Some(m) = &self.mesh {
            m.write_triangles(queue, first, corners, normals);
        }
    }

    /// Shows `meshes`, the scene's other shown objects, faded behind the
    /// active one (uploading each once); empty for none. They are not
    /// picked or marked.
    pub fn set_others(&mut self, device: &wgpu::Device, meshes: &[&RawMesh]) {
        let max = device.limits().max_storage_buffer_binding_size;
        let full = self.full.is_some();
        self.others = meshes
            .iter()
            .map(|m| {
                if m.live_face_count() != m.face_count() {
                    m.compacted()
                } else {
                    (*m).clone()
                }
            })
            .filter_map(|m| GpuMesh::upload(device, &m, self.origin, full, max, self.smooth_angle))
            .map(|g| {
                let group = self.full.as_ref().and_then(|p| bind_mesh(device, p, &g));
                (g, group)
            })
            .collect();
    }

    /// Writes `mesh`'s selection, and the weights of its vertex group
    /// `group`, over the shown one's: `mesh` is the mesh last shown.
    pub fn set_marks(
        &self,
        queue: &wgpu::Queue,
        mesh: &RawMesh,
        group: Option<usize>,
        zero: crate::mesh::ZeroWeights,
    ) {
        if let Some(m) = &self.mesh {
            m.write_marks(queue, mesh, group, zero);
        }
    }

    /// Lights the display triangles `first..end` as hovered; an empty range
    /// for none.
    pub fn set_hover(&mut self, first: u32, end: u32) {
        self.hover = (first, end);
    }

    /// Lights point `a` as hovered, or with `b` too the edge from `a` to
    /// `b`; by mesh index, `None` for none.
    pub fn set_hover_points(&mut self, a: Option<u32>, b: Option<u32>) {
        self.hover_points = (a, b);
    }

    /// The scene rendered afresh at `width × height` and read back: rows of
    /// sRGB RGBA bytes, top first (Export Canvas Image, SD-SW-008). The
    /// canvas's own targets are kept as they were. `None` if the read back
    /// fails.
    pub fn read_image(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera: &Camera,
        style: &RenderStyle,
        width: u32,
        height: u32,
    ) -> Option<Vec<u8>> {
        let (width, height) = (width.max(1), height.max(1));
        let kept = self.targets.take();
        let _ = self.render(device, queue, camera, style, width, height);
        let out = self
            .targets
            .as_ref()
            .and_then(|t| read_texture(device, queue, &t.resolve, width, height));
        self.targets = kept;
        out
    }

    /// The display triangle nearest the camera at each pixel of a
    /// `width × height` view through `camera`, plus one (0: none), row by
    /// row from the top. `None` without the shader-drawn display, which the
    /// pass needs. Blocks until the GPU has drawn it.
    pub fn face_ids(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> Option<Vec<u32>> {
        let (Some(p), Some(m), Some(g)) = (&self.full, &self.mesh, &self.mesh_group) else {
            return None;
        };
        let (width, height) = (width.max(1), height.max(1));
        let aspect = f64::from(width) / f64::from(height);
        let uniforms = self.uniforms(camera, &RenderStyle::default(), aspect, height);
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let target = |label, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let ids = target("face ids", ID_FORMAT);
        let depth = target("face ids depth", DEPTH_FORMAT);
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("face ids readback"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("face ids"),
        });
        {
            let ids_view = ids.create_view(&wgpu::TextureViewDescriptor::default());
            let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("face ids pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &ids_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            draw_full(&mut pass, &p.ids, m, g);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &ids,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            extent,
        );
        queue.submit([encoder.finish()]);
        let (send, receive) = std::sync::mpsc::channel();
        readback.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = send.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        receive.recv().ok()?.ok()?;
        let mut out = Vec::with_capacity(width as usize * height as usize);
        {
            let bytes = readback.get_mapped_range(..).ok()?;
            for y in 0..height as usize {
                let start = y * row as usize;
                let line = &bytes[start..start + width as usize * 4];
                out.extend(
                    line.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|b| u32::from_le_bytes(*b)),
                );
            }
        }
        readback.unmap();
        Some(out)
    }

    /// The uniforms for a frame through `camera` at `aspect`, `height`
    /// pixels high.
    fn uniforms(&self, camera: &Camera, style: &RenderStyle, aspect: f64, height: u32) -> Uniforms {
        let view_proj = camera
            .view_proj(aspect, self.origin)
            .as_mat4()
            .to_cols_array_2d();
        let dash = (camera.world_per_pixel(f64::from(height)) * DASH_PIXELS) as f32;
        let dir = |d: DVec3| d.as_vec3().extend(0.0).to_array();
        let lit = |p: Option<u32>| {
            p.and_then(|p| self.mesh.as_ref()?.uploaded(p))
                .map_or(0, |i| i + 1)
        };
        let mode = match style.mode {
            DrawMode::Wireframe => 0.0,
            DrawMode::Solid => 1.0,
            DrawMode::SolidEdges => 2.0,
        };
        let shade = match style.shade {
            Shade::Flat => 0.0,
            Shade::Smooth => 1.0,
            Shade::Matcap => 2.0,
        };
        Uniforms {
            view_proj,
            dash: [dash, 0.0, 0.0, 0.0],
            forward: dir(camera.forward()),
            right: dir(camera.right()),
            up: dir(camera.up()),
            style: [
                mode,
                shade,
                f32::from(u8::from(style.xray)),
                if style.mask && style.overlays {
                    2.0
                } else {
                    f32::from(u8::from(style.groups))
                },
            ],
            hover: [
                self.hover.0,
                self.hover.1,
                lit(self.hover_points.0),
                lit(self.hover_points.1),
            ],
            select: [
                // The kind, plus 4 when the wire is drawn, plus 8 with the
                // overlays off.
                match style.elements {
                    Kind::Faces => 0.0,
                    Kind::Vertices => 1.0,
                    Kind::Edges => 2.0,
                } + if style.wire { 4.0 } else { 0.0 }
                    + if style.overlays { 0.0 } else { 8.0 },
                (aspect * f64::from(height)) as f32,
                height as f32,
                style.point_size,
            ],
            background: style.background,
        }
    }

    /// Whether the shown mesh (or, with none, the next one) gets the
    /// shader-drawn display: edges, Smooth, Matcap and X-Ray.
    pub fn full_display(&self) -> bool {
        self.full.is_some() && (self.mesh.is_none() || self.mesh_group.is_some())
    }

    /// Renders the scene for `camera` into a `width × height` texture.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera: &Camera,
        style: &RenderStyle,
        width: u32,
        height: u32,
    ) -> RenderOutput<'_> {
        let size = (width.max(1), height.max(1));
        let recreated = self.targets.as_ref().is_none_or(|t| t.size != size);
        if recreated {
            self.targets = Some(Targets::new(device, size));
        }

        let aspect = f64::from(size.0) / f64::from(size.1);
        let uniforms = self.uniforms(camera, style, aspect, size.1);
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
        let [r, g, b, a] = style.background.map(f64::from);
        let clear = wgpu::Color { r, g, b, a };

        let Some(targets) = self.targets.as_ref() else {
            unreachable!("targets were created above");
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("canvas"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("canvas pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.msaa_view,
                    depth_slice: None,
                    resolve_target: Some(&targets.resolve_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            // The other objects, faded; see-through as the active one is in
            // X-Ray and Wireframe.
            let see_through = style.xray || style.mode == DrawMode::Wireframe;
            for (mesh, group) in &self.others {
                match (&self.full, group) {
                    (Some(p), Some(g)) => {
                        let pipeline = if see_through { &p.blended } else { &p.faded };
                        draw_full(&mut pass, pipeline, mesh, g);
                    }
                    _ => {
                        pass.set_pipeline(&self.face_pipeline);
                        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                    }
                }
            }
            // The shader-drawn mesh, and whether it is blended: blended
            // faces go after the axes, so the axes show through them.
            let full = match (&self.full, &self.mesh, &self.mesh_group) {
                (Some(p), Some(m), Some(g)) => {
                    let blended = style.xray || style.mode == DrawMode::Wireframe;
                    Some((if blended { &p.blended } else { &p.opaque }, m, g, blended))
                }
                _ => None,
            };
            match full {
                Some((pipeline, mesh, group, false)) => {
                    draw_full(&mut pass, pipeline, mesh, group);
                }
                Some(_) => {}
                None => {
                    if let Some(mesh) = &self.mesh {
                        pass.set_pipeline(&self.face_pipeline);
                        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                    }
                }
            }
            pass.set_pipeline(&self.line_pipeline);
            if let Some(buf) = self.axes.buffer.as_ref().filter(|_| style.show_axes) {
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.draw(0..self.axes.count, 0..1);
            }
            if let Some(buf) = self.wires.buffer.as_ref() {
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.draw(0..self.wires.count, 0..1);
            }
            if let Some((pipeline, mesh, group, true)) = full {
                draw_full(&mut pass, pipeline, mesh, group);
            }
            if let Some(buf) = self.overlay.buffer.as_ref().filter(|_| style.overlays) {
                pass.set_pipeline(&self.overlay_pipeline);
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.draw(0..self.overlay.count, 0..1);
            }
        }
        queue.submit([encoder.finish()]);

        RenderOutput {
            view: &targets.resolve_view,
            recreated,
        }
    }
}

/// `mesh`'s buffers for the shader-drawn display, if it has them.
fn bind_mesh(device: &wgpu::Device, p: &FullPipelines, m: &GpuMesh) -> Option<wgpu::BindGroup> {
    let f = m.full.as_ref()?;
    Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("mesh buffers"),
        layout: &p.layout,
        entries: &[
            whole(0, &m.vertices),
            whole(1, &f.normals),
            whole(2, &m.indices),
            whole(3, &f.edges),
            whole(4, &f.select),
            whole(5, &f.weights),
            whole(6, &f.points),
            whole(7, &f.edge_select),
        ],
    }))
}

/// `texture`'s `width × height` pixels of 4 bytes, read back, rows top
/// first with the copy's row padding taken out.
fn read_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("image readback"),
        size: u64::from(row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("image readback"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let (send, receive) = std::sync::mpsc::channel();
    readback.map_async(wgpu::MapMode::Read, .., move |r| {
        let _ = send.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
    receive.recv().ok()?.ok()?;
    let line = width as usize * 4;
    let mut out = Vec::with_capacity(line * height as usize);
    {
        let bytes = readback.get_mapped_range(..).ok()?;
        for y in 0..height as usize {
            let start = y * row as usize;
            out.extend_from_slice(&bytes[start..start + line]);
        }
    }
    readback.unmap();
    Some(out)
}

/// Binding `binding` of a bind group: the whole of `buffer`.
fn whole(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

/// Draws `mesh` with the shader-drawn display: one vertex per corner, read
/// from the storage buffers in `group`.
fn draw_full(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    mesh: &GpuMesh,
    group: &wgpu::BindGroup,
) {
    pass.set_pipeline(pipeline);
    pass.set_bind_group(1, group, &[]);
    pass.draw(0..mesh.index_count, 0..1);
}

/// The shader-drawn display's pipelines, with the uniforms' `layout` as
/// group 0 and the mesh buffers as group 1.
fn full_pipelines(device: &wgpu::Device, uniforms: &wgpu::BindGroupLayout) -> FullPipelines {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("mesh shader"),
        source: wgpu::ShaderSource::Wgsl(format!("{UNIFORMS}{MESH_SHADER}").into()),
    });
    let storage = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("mesh buffers layout"),
        entries: &[
            storage(0),
            storage(1),
            storage(2),
            storage(3),
            storage(4),
            storage(5),
            storage(6),
            storage(7),
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("mesh pipeline layout"),
        bind_group_layouts: &[Some(uniforms), Some(&layout)],
        immediate_size: 0,
    });
    let make = |label, entry, depth_write: bool, blend: Option<wgpu::BlendState>| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_mesh"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLE_COUNT,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let ids = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("face ids"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_id"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_id"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: ID_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    FullPipelines {
        ids,
        opaque: make("mesh faces", "fs_mesh", true, None),
        faded: make("other objects", "fs_faded", true, None),
        blended: make(
            "mesh see-through",
            "fs_mesh",
            false,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        ),
        layout,
    }
}
