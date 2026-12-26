//! The words io.js, xml.js, solids.js and skp-import.js say: the English strings of ModelCraft 0.5's 'lang/en.json'
//! for the keys they use (copied unchanged). A key not here falls back to cc-m3d's table, then to the key itself.

#[allow(unused_imports)]
const EN: &[(&str, &str)] = &[
    ("abc.damaged", "This Alembic file is damaged: {why}."),
    ("abc.group", "Group"),
    ("abc.hdf5", "This Alembic file uses the old HDF5 layout, which ModelCraft does not read. Save it again as an Ogawa Alembic file."),
    ("abc.mesh", "Mesh"),
    ("abc.not_abc", "This is not an Alembic file."),
    ("abc.note.kind", "{kind} objects"),
    ("abc.note.small_faces", "faces with fewer than three corners"),
    ("abc.too_big", "This Alembic file is larger than ModelCraft reads."),
    ("abc.version", "This Alembic file is version {version}, which ModelCraft does not read."),
    ("abc.why.not_closed", "it was not closed when it was written"),
    ("app.import.default", "Import"),
    ("app.import.skp.bad", "This is not a SketchUp model ModelCraft can read."),
    ("app.import.skp.component", "Component"),
    ("app.import.skp.empty", "This SketchUp model has nothing to show: no faces, edges, groups or components."),
    ("app.import.skp.group", "Group"),
    ("app.import.skp.skip.images", "pictures"),
    ("app.import.skp.skip.nested", "components nested too deep or inside themselves"),
    ("app.solid.a_solid", "A solid"),
    ("app.solid.empty", "Nothing is left: the result is empty."),
    ("app.solid.empty.intersect", "These solids do not overlap: nothing is shared."),
    ("app.solid.gone", "The open group is gone."),
    ("app.solid.intersect", "Intersect"),
    ("app.solid.need.subtract", "Subtract needs a solid to cut and a solid to take away."),
    ("app.solid.need.two", "This needs two solids or more."),
    (
        "app.solid.open",
        "{name} is not a solid: every edge must join exactly two faces. Select it: Entity info says why, and Fix mends the simple cases.",
    ),
    ("app.solid.subtract", "Subtract"),
    ("app.solid.union", "Union"),
    ("app.undo.import_dae", "Import Collada"),
    ("app.undo.import_gltf", "Import glTF"),
    ("app.undo.import_obj", "Import OBJ"),
    ("app.undo.import_site", "Import site plan"),
    ("app.undo.import_skp", "Import SketchUp model"),
    ("ccdm.app.block", "Block"),
    ("ccdm.app.curves", "Curves"),
    ("ccdm.app.curves_on", "Curves on {layer}"),
    ("ccdm.app.default", ".3dm import"),
    (
        "ccdm.app.done",
        "Imported {file}: {meshes} meshes ({faces} faces), {curves} curves, {placements} block placements, {tags} layers as tags.",
    ),
    ("ccdm.app.no_block", "block placements with no block"),
    ("ccdm.app.notes", "Notes: {notes}"),
    ("ccdm.app.object", "Object"),
    ("ccdm.app.sources", "Surfaces: {cached} faces from the meshes saved in the file, {ours} tessellated by CadCraft."),
    ("ccdm.app.user_text", "{n} objects carry user text."),
    ("ccsc.err.bad_index", "The file is damaged: a body points to something that is not there."),
    ("ccsc.err.bad_json", "The file is damaged: {part} cannot be read."),
    ("ccsc.err.bad_record", "The file is damaged: a body's record does not hold together."),
    ("ccsc.err.bad_surface", "It has a surface that is flattened to a line or point."),
    ("ccsc.err.bad_value", "The file is damaged: a stored value cannot be read."),
    ("ccsc.err.bad_zip", "This is not a design package ModelCraft can read: its zip directory is damaged or of a kind it does not accept."),
    ("ccsc.err.body", "This body could not be read."),
    ("ccsc.err.body_version", "This body is stored in a form ModelCraft does not read ({version})."),
    ("ccsc.err.budget", "The file holds more items than ModelCraft accepts from a file."),
    ("ccsc.err.container_version", "This package form is not one ModelCraft reads ({version})."),
    ("ccsc.err.curve_kind", "It has an edge curve of a kind ModelCraft does not read ({kind})."),
    ("ccsc.err.damaged", "The file is damaged: {part} cannot be unpacked."),
    ("ccsc.err.depth", "Its geometry is nested too deeply to read."),
    ("ccsc.err.edge_off", "An edge's curve does not reach its end points (off by {off} mm)."),
    ("ccsc.err.edge_off_face", "An edge does not lie on its face (off by {off} mm)."),
    ("ccsc.err.intersection", "A curve where two surfaces meet could not be traced (off by {off} mm)."),
    ("ccsc.err.no_kernel", "ModelCraft's geometry kernel is not ready."),
    ("ccsc.err.no_part", "This is not a design package: {part} is missing."),
    ("ccsc.err.not_design", "This file is not a .sc or .solidcraft design."),
    ("ccsc.err.nothing", "None of the bodies could be made into a ModelCraft body."),
    ("ccsc.err.other", "It could not be read ({code})."),
    ("ccsc.err.surface_kind", "It has a surface of a kind ModelCraft does not read ({kind})."),
    ("ccsc.err.timeout", "This body took more than three minutes and was stopped."),
    ("ccsc.err.too_big", "The file, or a part of it, is larger than {mb} MB."),
    ("ccsc.err.triangulate", "A face could not be turned into triangles."),
    ("ccsc.err.truncated", "The file is cut short or damaged: part of it ends too early."),
    ("ccsc.err.worker", "The background task that reads this body stopped."),
    ("ccsc.note.bad_placement", "The placement \"{name}\" is damaged and was not used."),
    ("ccsc.note.blob_bad", "The file imported by \"{name}\" is missing or damaged."),
    (
        "ccsc.note.materials",
        "{n} bodies have a physical material. Material data, and any color that came only from a material, does not come in.",
    ),
    (
        "ccsc.note.newer",
        "The design says it is format {n}; ModelCraft's reader was written for formats up to {known}. The saved solids are read when their layout is known; check them with care.",
    ),
    ("ccsc.note.placements_cut", "The design places more copies than ModelCraft reads; only the first {n} came."),
    ("ccsc.note.unplaced", "{n} saved bodies belong to a component that is placed nowhere, so they are not shown: {names}"),
    ("convert.skip.curves", "curves left out (too many pieces)"),
    ("fbx.damaged", "This FBX file is damaged: {why}."),
    ("fbx.group", "Group"),
    ("fbx.mesh", "Mesh"),
    ("fbx.not_fbx", "This is not an FBX file."),
    ("fbx.note.area_light", "area and volume lights"),
    ("fbx.note.directional", "directional lights (the sun lights the model)"),
    ("fbx.note.kind", "{kind} geometry (only meshes are read)"),
    ("fbx.note.no_texture", "textures whose picture is not in the file and was not given (faces keep their color)"),
    ("fbx.note.open_polygon", "a polygon list that does not end"),
    ("fbx.note.small_faces", "faces with fewer than three corners"),
    ("fbx.too_big", "This FBX file is larger than ModelCraft reads."),
    ("fbx.version", "This FBX file is version {version}, which ModelCraft does not read (it reads FBX 7, from 2011 on)."),
    ("gltf.damaged", "This glTF file is damaged: {why}."),
    ("gltf.extension", "This glTF file needs the {name} extension, which ModelCraft does not read yet."),
    ("gltf.mesh", "Mesh"),
    ("gltf.missing", "This .gltf file needs \"{file}\": open the .glb version, or drop the .gltf together with its files."),
    ("gltf.node", "Node {n}"),
    ("gltf.not_gltf", "This is not a glTF file."),
    ("gltf.note.area_lamp", "area lamps (glTF has no area light)"),
    ("gltf.note.degenerate", "triangles with no area"),
    ("gltf.note.directional", "directional lights (the sun lights the model)"),
    ("gltf.note.extension", "parts that use the {name} extension (left out)"),
    ("gltf.note.image_kind", "textures in a picture format ModelCraft does not read (faces keep their color)"),
    ("gltf.note.image_missing", "textures whose image file was not given (faces keep their color)"),
    ("gltf.note.ktx2", "KTX2 textures (faces keep their color)"),
    ("gltf.note.lamp_off", "lamps that are switched off"),
    ("gltf.note.lines", "line sets (a mesh holds faces)"),
    ("gltf.note.no_positions", "primitives without positions"),
    ("gltf.note.pointer", "animated material or light properties"),
    ("gltf.note.points", "point sets (a mesh holds faces)"),
    ("gltf.note.texture_colour", "materials whose texture could not be kept (faces keep their color)"),
    ("gltf.note.variants", "material variants (the default one is used)"),
    ("gltf.too_big", "This glTF file is larger than ModelCraft reads."),
    ("gltf.version", "This glTF file is version {version}; ModelCraft reads glTF 2.0."),
    ("io.import.sc.empty", "bodies with no faces"),
    ("io.import.sc.facecolours", "faces with a color of their own (one color per body comes in)"),
    ("io.import.sc.hidden", "hidden bodies not brought in"),
    ("io.import.sc.toomany", "bodies over the limit of {n}"),
    ("io.import.sc.unread", "bodies that could not be read"),
    ("m3d.dwg.this_is_not_a_dwg_drawing", "This is not a DWG drawing (its first bytes are not a DWG version mark)."),
    ("m3d.dwg.unknown", "unknown"),
    ("m3d.dwg.unknown_reason", "unknown reason"),
    (
        "m3d.dwg.unreadable",
        "This drawing could not be read ({why}). It may be damaged, or saved in a DWG version the reader does not handle ({version}).",
    ),
    ("m3d.io.a_buffer_has_no_data", "a buffer has no data"),
    ("m3d.io.a_buffer_is_wrong", "a buffer is wrong"),
    ("m3d.io.a_buffer_view_is_missing", "a buffer view is missing"),
    ("m3d.io.a_buffer_view_points_at_a", "a buffer view points at a missing buffer"),
    ("m3d.io.a_buffer_view_runs_past_its", "a buffer view runs past its buffer"),
    ("m3d.io.a_buffer_view_stride_is_wrong", "a buffer view stride is wrong"),
    ("m3d.io.a_chunk_runs_past_the_end", "a chunk runs past the end of the file"),
    ("m3d.io.a_node_transform_is_not_a", "a node transform is not a number"),
    ("m3d.io.a_position_source_has_no_data", "a position source has no data"),
    ("m3d.io.a_vertex_is_not_a_number", "a vertex is not a number or is more than 10,000 km out"),
    ("m3d.io.an_accessor_has_an_unknown_number", "an accessor has an unknown number type"),
    ("m3d.io.an_accessor_has_an_unknown_shape", "an accessor has an unknown shape"),
    ("m3d.io.an_accessor_is_missing", "an accessor is missing"),
    ("m3d.io.an_accessor_is_too_big", "an accessor is too big"),
    ("m3d.io.an_accessor_runs_past_its_buffer", "an accessor runs past its buffer view"),
    ("m3d.io.an_index_points_past_the_vertices", "an index points past the vertices"),
    ("m3d.io.bad_face", "bad face"),
    ("m3d.io.cameras_and_lights", "cameras and lights"),
    ("m3d.io.character_no_glyph_drawn_as_a", "character (no glyph, drawn as a box)"),
    ("m3d.io.convex_meshes", "convex meshes"),
    ("m3d.io.curves_and_surfaces", "curves and surfaces"),
    ("m3d.io.dae_bad", "This Collada file could not be read: {why}."),
    ("m3d.io.dae_root", "This is not a Collada (.dae) file (its root element is <{name}>)."),
    ("m3d.io.dae_short_source", "a position source in \"{name}\" is shorter than it says"),
    ("m3d.io.dae_vcount", "a polylist's vcount runs past its indices"),
    ("m3d.io.degenerate_face", "degenerate face"),
    ("m3d.io.dimension_missing_block", "DIMENSION (missing block)"),
    ("m3d.io.dimension_nested_too_deep", "DIMENSION (nested too deep)"),
    ("m3d.io.dxf_code", "This file is not a readable DXF (bad group code on line {line})."),
    ("m3d.io.gltf_bad", "This glTF file could not be read: {why}."),
    ("m3d.io.gltf_external", "This glTF file keeps its data in a separate file (\"{uri}\"). Export it as a single .glb and open that."),
    ("m3d.io.insert_missing_block", "INSERT (missing block)"),
    ("m3d.io.insert_nested_too_deep", "INSERT (nested too deep)"),
    ("m3d.io.it_has_no_json_part", "it has no JSON part"),
    ("m3d.io.it_is_neither_a_glb_nor", "it is neither a .glb nor .gltf JSON"),
    ("m3d.io.its_json_part_is_broken", "its JSON part is broken"),
    ("m3d.io.lines", "lines"),
    ("m3d.io.meshes_without_positions", "meshes without positions"),
    ("m3d.io.missing", "missing <{kind}> elements"),
    ("m3d.io.nodes_nested_too_deep_or_inside", "nodes nested too deep or inside themselves"),
    ("m3d.io.obj_vertex", "This OBJ file has a vertex that is not a number (line \"{line}\")."),
    ("m3d.io.only_gltf_2_0_is_supported", "only glTF 2.0 is supported"),
    ("m3d.io.points", "points"),
    ("m3d.io.positions_are_not_3d", "positions are not 3D"),
    ("m3d.io.primitive_without_positions", "primitive without positions"),
    ("m3d.io.references_to_other_files", "references to other files"),
    ("m3d.io.skinned_or_morphed_meshes", "skinned or morphed meshes"),
    ("m3d.io.sparse_accessors_are_not_supported", "sparse accessors are not supported"),
    ("m3d.io.spline_no_points", "SPLINE (no points)"),
    ("m3d.io.text_over_the_text_limit", "TEXT (over the text limit)"),
    ("m3d.io.textures_faces_keep_no_colour", "textures (faces keep no colour)"),
    ("m3d.io.this_collada_file_has_more_than", "This Collada file has more than 2 million faces: too big to model with here."),
    ("m3d.io.this_collada_file_has_no_geometry", "This Collada file has no geometry ModelCraft can import."),
    ("m3d.io.this_collada_file_is_too_big", "This Collada file is too big to model with here (over 2 million vertices)."),
    ("m3d.io.this_drawing_has_more_than_2", "This drawing has more than 2 million line pieces: too big to bring in here."),
    ("m3d.io.this_drawing_has_more_than_200", "This drawing has more than 200,000 hatches and 3D faces: too big to bring in here."),
    (
        "m3d.io.this_drawing_reaches_more_than_10",
        "This drawing reaches more than 10,000 km from its origin: move it closer to 0,0 in the CAD program and try again.",
    ),
    ("m3d.io.this_dwg_could_not_be_read", "This DWG could not be read."),
    ("m3d.io.this_dxf_file_could_not_be", "This DXF file could not be read as text."),
    ("m3d.io.this_gltf_file_is_too_big", "This glTF file is too big to model with here (over 2 million vertices)."),
    ("m3d.io.this_is_a_binary_dxf_save", "This is a binary DXF. Save it as ASCII DXF and try again."),
    ("m3d.io.this_model_is_too_big_to", "This model is too big to export as DXF or DWG (more than 2 million objects)."),
    ("m3d.io.this_obj_file_could_not_be", "This OBJ file could not be read as text."),
    ("m3d.io.this_obj_file_has_more_than", "This OBJ file has more than 2 million vertices: too big to model with here."),
    ("m3d.io.this_obj_file_has_more_than_2", "This OBJ file has more than 2 million faces: too big to model with here."),
    ("m3d.io.transforms", "{name} transforms"),
    ("m3d.io.without_vertices", "{kind} without vertices"),
    ("m3d.xml.a_tag_without_a_name", "a tag without a name"),
    ("m3d.xml.an_unclosed_cdata_section", "an unclosed CDATA section"),
    ("m3d.xml.an_unclosed_comment", "an unclosed comment"),
    ("m3d.xml.an_unclosed_declaration", "an unclosed declaration"),
    ("m3d.xml.an_unclosed_end_tag", "an unclosed end tag"),
    ("m3d.xml.an_unclosed_processing_instruction", "an unclosed processing instruction"),
    ("m3d.xml.an_unclosed_start_tag", "an unclosed start tag"),
    ("m3d.xml.bad", "This file is not well-formed XML ({why})."),
    ("m3d.xml.more_than_one_root_element", "more than one root element"),
    ("m3d.xml.no_root_element", "no root element"),
    ("m3d.xml.this_file_is_not_text", "This file is not text."),
    ("m3d.xml.toobig", "This file has more than {n} XML elements: too big to read here."),
    ("nas.err.binary", "This is not a text mesh file. NASTRAN bulk data is plain text."),
    ("nas.err.element", "An element with {n} nodes cannot be written."),
    ("nas.err.no_elements", "No elements this app reads were found in the file."),
    ("nas.err.no_grid", "No nodes (GRID cards) were found in the file."),
    ("nas.err.not_finite", "A coordinate is not a number."),
    ("nas.err.too_big", "The file is larger than {mb} MB."),
    ("nas.err.too_many", "The mesh has more than {max} nodes or elements."),
    ("nas.skip.bad", "unreadable nodes or elements"),
    ("obj.note.maps", "texture maps other than the color map (bump, normal, …)"),
    ("ply.bad", "This PLY file is damaged: {why}."),
    ("ply.not_ply", "This is not a PLY file."),
    ("ply.note.element", "elements named \"{name}\" (left out)"),
    ("ply.note.points", "points without faces (a point cloud: open it in BimCraft or CivilCraft)"),
    ("ply.note.small_faces", "faces with fewer than three corners"),
    ("ply.why.count", "it has an impossible count"),
    ("ply.why.format", "it names an unknown format ({format})"),
    ("ply.why.header", "its header is broken"),
    ("ply.why.index", "a face points past the vertices"),
    ("ply.why.no_indices", "its faces have no vertex list"),
    ("ply.why.no_vertices", "it has no vertices"),
    ("ply.why.number", "it holds a value that is not a number"),
    ("ply.why.short", "it ends before its last element"),
    ("ply.why.type", "it names an unknown type ({type})"),
    ("step.err.bad_file", "The STEP file could not be read: its data section is missing or damaged."),
    ("step.err.no_faces_built", "None of the faces in the STEP file could be made into triangles."),
    ("step.err.no_solids", "The STEP file holds no solid or surface body: there is nothing to bring in."),
    ("step.err.not_step", "That is not a STEP file: it does not start with ISO-10303-21."),
    ("step.err.too_big", "That STEP file is too big (over {mb} MB) to open here."),
    ("step.err.too_many", "The STEP file has more than {max} entries, more than can be opened here."),
    ("step.err.too_many_faces", "The STEP file has more than {max} faces, more than can be opened here."),
    ("step.err.too_many_instances", "The STEP file places its parts too many times to open here."),
    ("step.err.too_many_triangles", "The STEP file needs more than {max} triangles, more than can be opened here."),
    ("step.note.deep", "The file nests its parts more than 32 deep; the deeper ones were left out."),
    ("step.note.no_units", "The file names no length unit; millimeters were used."),
    ("step.note.schema", "The file names its schema \"{schema}\", not AP203, AP214 or AP242; it was read as those are."),
    ("stl.bad", "This STL file is damaged: {why}."),
    ("stl.not_stl", "This is not an STL file."),
    ("stl.note.degenerate", "triangles with no area"),
    ("stl.too_big", "This STL file is larger than ModelCraft reads (20 million triangles)."),
    ("stl.why.number", "a corner is not a sane number"),
    ("stl.why.short", "it ends before its last triangle"),
    ("sx.split.sheet.conn.none", "no connectors (glue)"),
    ("sx.split.sheet.joint", "Pieces {a} and {b} (number {label} on both faces): {what}"),
    (
        "sx.split.sheet.note",
        "Each joint carries the same number on both faces. A peg, key or dovetail goes into the matching hole or slot; a dowel pin goes half into each side; check the magnets' poles before gluing them in.",
    ),
    (
        "sx.split.sheet.note.jigsaw",
        "Each joint carries the same number on both faces. Lay the pieces face down on a flat table and slide each jigsaw tab into its pocket from the face.",
    ),
    (
        "sx.split.sheet.note.teeth",
        "Each joint carries the same number on both faces. Lay the pieces flat and slide them together along the teeth, or press them straight in from the side.",
    ),
    ("sx.split.sheet.piece", "Piece {n}: {x} × {y} × {z} mm, {cm3} cm³"),
];

/// The plural objects of the assembly sheet's English strings (`t(key, {n})` in i18n.js: `one` for exactly 1, else
/// `other`). Their es-MX forms come from the Spanish catalog.
#[allow(unused_imports)]
const EN_PLURAL: &[(&str, &str, &str)] = &[
    ("step.note.damaged", "{n} damaged line in the file was skipped.", "{n} damaged lines in the file were skipped."),
    (
        "step.note.unknown_curve",
        "{n} edge of a kind that is not read ({type}) was skipped.",
        "{n} edges of a kind that is not read ({type}) were skipped.",
    ),
    (
        "step.note.unknown_surface",
        "{n} face of a kind that is not read ({type}) was skipped.",
        "{n} faces of a kind that is not read ({type}) were skipped.",
    ),
    (
        "step.note.complex_tess",
        "{n} triangle set of a kind that is not read was skipped.",
        "{n} triangle sets of a kind that is not read were skipped.",
    ),
    (
        "step.note.faces_failed",
        "{n} face could not be made into triangles and was left out.",
        "{n} faces could not be made into triangles and were left out.",
    ),
    (
        "step.note.transform",
        "{n} placement of a kind that is not read was left where it was drawn.",
        "{n} placements of a kind that is not read were left where they were drawn.",
    ),
    (
        "step.face_coarse",
        "{n} face is drawn with coarser triangles than the rest.",
        "{n} faces are drawn with coarser triangles than the rest.",
    ),
    (
        "step.face_points_cap",
        "{n} face reached the point limit and is drawn coarser.",
        "{n} faces reached the point limit and are drawn coarser.",
    ),
    ("step.face_unbounded", "{n} face with no edges around it was left out.", "{n} faces with no edges around them were left out."),
    (
        "step.face_many_wraps",
        "{n} face wraps around more than twice; it may be drawn wrongly.",
        "{n} faces wrap around more than twice; they may be drawn wrongly.",
    ),
    (
        "step.face_open_wrap",
        "{n} face goes round its surface without closing; it may be drawn wrongly.",
        "{n} faces go round their surface without closing; they may be drawn wrongly.",
    ),
    (
        "step.face_outer_and_wraps",
        "{n} face has an outline and also goes round its surface; it may be drawn wrongly.",
        "{n} faces have an outline and also go round their surface; they may be drawn wrongly.",
    ),
    ("sx.split.sheet.conn.dovetail", "1 dovetail", "{n} dovetails"),
    ("sx.split.sheet.conn.dowel", "1 dowel", "{n} dowels"),
    ("sx.split.sheet.conn.jigsaw", "1 jigsaw tab", "{n} jigsaw tabs"),
    ("sx.split.sheet.conn.key", "1 square key", "{n} square keys"),
    ("sx.split.sheet.conn.magnet", "1 pair of magnet pockets", "{n} pairs of magnet pockets"),
    ("sx.split.sheet.conn.peg", "1 peg", "{n} pegs"),
    ("sx.split.sheet.conn.teeth", "1 tooth", "{n} teeth"),
    ("sx.split.sheet.pins", "1 printed dowel pin, {d} mm across, {l} mm long", "{n} printed dowel pins, {d} mm across, {l} mm long"),
    ("sx.split.sheet.title", "Assembly: 1 piece", "Assembly: {n} pieces"),
];

/// The string of a key in the language now (es-MX: ModelCraft's Spanish file first), else English.
pub fn lookup(key: &str) -> Option<&'static str> {
    if let Some(s) = cc_m3d::i18n::ES.text(key, None) {
        return Some(s);
    }
    EN.binary_search_by(|(k, _)| (*k).cmp(key)).ok().and_then(|i| EN.get(i)).map(|(_, v)| *v)
}

/// 't(key, fills)'.
pub fn t(key: &str, vars: &[(&str, &str)]) -> String {
    match lookup(key) {
        Some(s) => cc_m3d::i18n::fill(s, vars),
        None => cc_m3d::i18n::t(key, vars),
    }
}

/// `t(key, {n, ...})` where the string is a plural object: the form for `n` (es-MX from the Spanish catalog, English
/// from [`EN_PLURAL`]), filled. Keys that are not plural objects fall back to [`t`].
pub fn t_plural(key: &str, n: f64, vars: &[(&str, &str)]) -> String {
    let ns = crate::num::s(n);
    if let Some(s) = cc_m3d::i18n::ES.text(key, Some(&ns)) {
        return cc_m3d::i18n::fill(s, vars);
    }
    if let Some((_, one, other)) = EN_PLURAL.iter().find(|(k, _, _)| *k == key) {
        return cc_m3d::i18n::fill(if n == 1.0 { one } else { other }, vars);
    }
    t(key, vars)
}

/// 'new Error(t(key))'.
pub fn err(key: &str) -> cc_m3d::Error {
    cc_m3d::Error::Msg(t(key, &[]))
}
/// 'new Error(t(key, fills))'.
pub fn err_with(key: &str, vars: &[(&str, &str)]) -> cc_m3d::Error {
    cc_m3d::Error::Msg(t(key, vars))
}

#[cfg(test)]
mod tests {

    #[test]
    fn sorted() {
        for w in super::EN.windows(2) {
            assert!(w[0].0 < w[1].0, "{} before {}", w[0].0, w[1].0);
        }
        assert_eq!(super::t("m3d.io.lines", &[]), "lines");
    }
}
