//! cmdnames.js (CadCraft 0.17.0, MW.859): a command typed by its name in the interface language. Only `labelPairs` is here:
//! every `[command, label key]` pair of the toolbars and menus first, then the menu styles'. The menu styles' list (`COMMANDS` of
//! input-cadcraft.js) is the caller's: a slice of `(sel, label)`.

/// command:key of every button label in ui.inc (cmdnames.js `UI`).
const UI: &str = "\
    NEW:ui.new OPEN:ui.open SAVE:ui.save SAVEAS:ui.save_as CLOSE:ui.close_drawing PLOT:ui.plot LINE:ui.line PLINE:ui.polyline \
    CIRCLE:ui.circle ARC:ui.arc RECTANG:ui.rectangle POLYGON:ui.polygon ELLIPSE:ui.ellipse SVGIN:toolbar.svgin \
    READYOUTLINE:toolbar.readyoutline TEXT:ui.text MTEXT:toolbar.mtext QRCODE:toolbar.qr TEXTPATH:toolbar.textpath MLINE:toolbar.mline \
    STYLE:toolbar.style HATCH:toolbar.hatch MOVE:ui.move MOCORO:toolbar.mocoro COPY:ui.copy ROTATE:ui.rotate SCALE:ui.scale \
    MIRROR:ui.mirror STRETCH:toolbar.stretch OFFSET:ui.offset MLEDIT:toolbar.mledit TRIM:ui.trim EXTEND:ui.extend FILLET:ui.fillet \
    CHAMFER:toolbar.chamfer EXPLODE:ui.explode ERASE:ui.erase WALL:plan2d.toolbar.wall WALLRECT:plan2d.walls.btn.rect \
    WALLSPLIT:plan2d.walls.btn.split WALLOFFSET:plan2d.walls.btn.offset DIMLINEAR:ui.linear DIMALIGNED:ui.aligned DIMANGULAR:ui.angle \
    DIMRADIUS:ui.radius DIMDIAMETER:ui.diameter MLEADER:toolbar.mleader CHAMFERNOTE:toolbar.chamfernote AUTOCONSTRAIN:ui.auto \
    GEOMCONSTRAINT:ui.constrain DIMCONSTRAINT:ui.dimension PARAMETERS:ui.parameters BLOCK:ui.make INSERT:ui.insert LIBRARY:ui.library \
    LAYOUT:ui.new_sheet MVIEW:ui.viewport UNDO:ui.undo REDO:ui.redo COPYCLIP:ui.copy PASTECLIP:ui.paste DOOR:plan2d.toolbar.door \
    WINDOW:plan2d.toolbar.window OPENING:plan2d.toolbar.opening OPENINGMODE:plan2d.toolbar.openingmode POINT:toolbar.point \
    GRADIENT:toolbar.gradient HATCHLIB:toolbar.hatchlib SHAPEFILL:toolbar.shapefill CONIC:toolbar.conic XLINE:toolbar.xline RAY:toolbar.ray \
    SKETCHLIVE:input.cmd.draw.sketchlive SKETCHFIX:input.cmd.draw.sketchfix DIVIDE:toolbar.divide MEASURE:toolbar.measurealong \
    BOUNDARY:toolbar.boundary WRAPOUTLINE:toolbar.wrapoutline BLEND:toolbar.blend REGION:toolbar.region DIMCONTINUE:toolbar.dimcontinue \
    DIMBASELINE:toolbar.dimbaseline DIMORDINATE:toolbar.dimordinate DIMARC:toolbar.dimarc DIMJOGGED:toolbar.dimjogged \
    DIMJOGLINE:toolbar.dimjogline QDIM:toolbar.qdim DIMBREAK:toolbar.dimbreak DIMSPACE:toolbar.dimspace DIMINSPECT:toolbar.diminspect \
    DIMOVERRIDE:toolbar.dimoverride DIMREASSOCIATE:toolbar.dimreassociate DIMREBUILD:toolbar.dimrebuild \
    DIMDISASSOCIATE:toolbar.dimdisassociate CENTERMARK:toolbar.centermark CENTERLINE:toolbar.centerline MLEADEREDIT:toolbar.mleaderedit \
    LEADER:toolbar.leader MLEADERSTYLE:toolbar.mleaderstyle TOLERANCE:toolbar.tolerance MLEADERALIGN:toolbar.mleaderalign \
    MLEADERCOLLECT:toolbar.mleadercollect OBJECTSCALE:toolbar.objectscale ANNOALLVISIBLE:toolbar.annoallvisible REVCLOUD:toolbar.revcloud \
    TXT2MTXT:toolbar.txt2mtxt TXTRECOVER:toolbar.txtrecover BREAKLINE:toolbar.breakline LEGACYTEXT:toolbar.legacytext TABLE:toolbar.table \
    LEGEND:toolbar.legend TABLEDIT:toolbar.tabledit TABLESTYLE:toolbar.tablestyle TABLEEXPORT:toolbar.tableexport \
    TABLEPASTE:toolbar.tablepaste DATALINK:toolbar.datalink DATALINKUPDATE:toolbar.datalinkupdate FIELD:toolbar.field \
    UPDATEFIELD:toolbar.updatefield DWGPROPS:toolbar.dwgprops REDLINE:input.cmd.annotate.redline REVIEWLINK:rlink.toolbar \
    REVNOTES:rnote.toolbar BEDIT:toolbar.bedit BCONSTRUCTION:input.cmd.blocks.bconstruction ATTDEF:toolbar.attdef BURST:toolbar.burst \
    NCOPY:toolbar.ncopy COUNT:toolbar.count BOMZONE:input.cmd.blocks.bomzone BOMTABLE:input.cmd.blocks.bomtable \
    BOMEDIT:input.cmd.blocks.bomedit BOMUPDATE:input.cmd.blocks.bomupdate CREDITS:input.cmd.blocks.credits \
    BOMEXPORT:input.cmd.blocks.bomexport XATTACH:toolbar.xattach XREFPANEL:toolbar.xref DELBLOCKS:toolbar.delblocks \
    BLOCKSPALETTE:toolbar.blockspalette CONTENT:content.title TOOLPALETTES:toolpal.title BCONVERT:toolbar.bconvert BSEARCH:toolbar.bsearch \
    BREPLACE:toolbar.breplace PASTEBLOCK:toolbar.pasteblock BLOCKREPLACE:toolbar.blockreplace MINSERT:toolbar.minsert \
    EATTEDIT:toolbar.eattedit BATTMAN:toolbar.battman TAGS:input.cmd.blocks.tags DATAEXTRACTION:toolbar.dataextraction \
    COUNTTABLE:toolbar.counttable DIAGRAM:input.cmd.blocks.diagram GDSIN:input.cmd.blocks.gds OLELIST:input.cmd.blocks.ole \
    REFEDIT:toolbar.refedit EXPORTPOINTS:toolbar.exportpoints DIST:toolbar.measure AREA:toolbar.area MEASUREGEOM:toolbar.measuregeom \
    FILL:toolbar.fill ISODRAFT:toolbar.isodraft ISOPLANE:toolbar.isoplane MASSPROP:toolbar.massprop XDLIST:toolbar.xdlist \
    XDATA:toolbar.xdata REGAPP:toolbar.regapp ISOLATEOBJECTS:toolbar.isolateobjects HIDEOBJECTS:toolbar.hideobjects \
    UNISOLATEOBJECTS:toolbar.unisolateobjects LAYLOCKFADE:toolbar.laylockfade EDITFADE:toolbar.editfade LAYERSTATE:toolbar.layerstate \
    UCS:toolbar.ucs UCSMAN:toolbar.ucsman UCSICON:toolbar.ucsicon TURNLEFT:toolbar.turn.left TURNRIGHT:toolbar.turn.right \
    TURNWORLD:toolbar.turn.world COMPARESETTINGS:toolbar.compare HISTORY:toolbar.history MAPLAYERS:toolbar.maplayers \
    AUTOSHEET:input.cmd.view.autosheet POINTCLOUDATTACH:toolbar.pcattach POINTCLOUD:toolbar.pointcloud LINKVIEWS:toolbar.linkviews \
    TOUCHCROSSHAIR:toolbar.touchcrosshair MODELBG:toolbar.modelbg ORIGINMARK:toolbar.originmark WHOHAS:toolbar.whohas \
    ETRANSMIT:toolbar.etransmit SVGOUT:toolbar.svgout AIOUT:toolbar.aiout WMFOUT:toolbar.wmfout PSDOUT:toolbar.psdout \
    PREVIEWFILE:toolbar.previewfile GISIMPORT:toolbar.gisimport AUDIT:toolbar.audit CHECKSTANDARDS:stds.toolbar.check STANDARDS:stds.title \
    REVIEWCHANGES:rev.toolbar RECOVER:toolbar.recover CLOSEALL:toolbar.closeall OPENIN3D:toolbar.open3d APPLOAD:toolbar.appload \
    SCRIPT:toolbar.script ALIASEDIT:toolbar.aliasedit LISPEDIT:toolbar.lispedit SHORTCUTS:toolbar.shortcuts \
    OPTIONKEYS:input.cmd.tools.optionkeys LASER:toolbar.laser BOXJOINT:toolbar.boxjoint FLOORS:plan2d.toolbar.floors \
    CLASSES:sx.classes.toolbar DOCUMENTS:sx.vault.toolbar WALLROT:input.cmd.wall.rectrot WALLPOLY:input.cmd.wall.polygon \
    WALLARC:input.cmd.wall.arccentre WALLTAN:input.cmd.wall.arctangent WALLPICK:input.cmd.wall.pick WALLTRACE:input.cmd.wall.trace \
    WALLSPLITGAP:input.cmd.wall.splitgap WALLDELSEG:input.cmd.wall.delsegment WALLREJOIN:input.cmd.wall.connect \
    WALLJOIN:input.cmd.wall.corner WALLDIM:input.cmd.wall.editdim WALLSTRETCH:input.cmd.wall.boxstretch WALLHOLD:input.cmd.wall.alignlock \
    WALLHOLDDIM:input.cmd.wall.lockdim WALLGRID:input.cmd.wall.gridlock WALLUNHOLD:input.cmd.wall.unlock WALLHOLDS:input.cmd.wall.locks \
    WALLJOINSTYLE:input.cmd.wall.joinstyle WALLDISJOIN:input.cmd.wall.disallow WALLJOINS:input.cmd.wall.joins VPCLIP:toolbar.vpclip \
    VPHIDE:toolbar.vphide VPSHOW:toolbar.vpshow MAKEVIEWPORT:toolbar.makeviewport PAGESETUP:toolbar.pagesetup PLOTSTYLES:toolbar.plotstyles \
    ARRAY:toolbar.array ARRAYPATH:toolbar.arrays.path ARRAYEDIT:toolbar.arrays.edit ARRAYCLOSE:toolbar.arrays.close TWEEN:toolbar.tween \
    ARRAYASSOCIATIVITY:toolbar.arrays.assoc HATCHGENERATEBOUNDARY:toolbar.hatchgb JOIN:toolbar.join MATCHPROP:toolbar.matchprop.long \
    BREAK:toolbar.break LENGTHEN:toolbar.lengthen OVERKILL:toolbar.overkill CLEANUP:toolbar.geomclean DRAWORDER:toolbar.draworder \
    TEXTTOFRONT:toolbar.texttofront HATCHTOBACK:toolbar.hatchtoback FLATTEN:toolbar.flatten ALIGN:toolbar.align \
    ALIGNPANEL:toolbar.alignpanel BESTFIT:toolbar.bestfit CHSPACE:toolbar.chspace EXTRIM:toolbar.extrim BOUNDARYCUT:bcut.title \
    OFFSETGAPTYPE:toolbar.offsetgaptype GROUP:toolbar.group UNGROUP:toolbar.ungroup GROUPEDIT:toolbar.groupedit PICKSTYLE:toolbar.pickstyle \
    CUTCLIP:ui.cut CUTBASE:ui.cut_base PASTEORIG:ui.paste_place PASTEAREA:ui.paste_area PASTESPEC:ui.paste_special \
    DUPLICATE:ui.duplicate_move ERASE:ui.delete SELECTALL:ui.select_all DESELECT:ui.select_none QSELECT:toolbar.qselect \
    SELECTIONSET:ui.selection_sets SELECTSIMILAR:toolbar.similar FIND:toolbar.find GCHORIZONTAL:ui.horizontal GCVERTICAL:ui.vertical \
    GCPARALLEL:ui.parallel GCPERPENDICULAR:ui.perpendicular GCCOINCIDENT:ui.coincident GCTANGENT:ui.tangent GCEQUAL:ui.equal GCFIX:ui.fix \
    GCCOLLINEAR:ui.collinear GCCONCENTRIC:ui.concentric GCSYMMETRIC:ui.symmetric DCLINEAR:ui.linear_dimensional \
    DCALIGNED:ui.aligned_dimensional DCANGULAR:ui.angular_dimensional DCRADIUS:ui.radius_dimensional DCDIAMETER:ui.diameter_dimensional \
    DCCONVERT:ui.convert_dimensions DELCONSTRAINT:ui.delete_constraints DCDISPLAY:ui.show_hide_dimensional_constraints \
    SWBOUT:ui.macro_solidworks_swb EXTRUDE:ui.extrude PRESSPULL:ui.presspull BOX:ui.box CYLINDER:ui.cylinder WEDGE:ui.wedge \
    3DORBIT:ui.orbit REVOLVE:toolbar.revolve SWEEP:toolbar.sweep UNION:toolbar.bool.union SUBTRACT:toolbar.bool.subtract \
    INTERSECT:toolbar.bool.intersect GLBOUT:ui.glb_gltf_viewers_web OBJOUT:ui.obj STLOUT:ui.stl_3d_printing_millimeters";

/// `UI_LABELS`: `UI.trim().split(/\s+/).map((p) => p.split(':'))`.
pub fn ui_labels() -> Vec<[String; 2]> {
    UI.split_whitespace()
        .map(|p| {
            let mut it = p.split(':');
            [it.next().unwrap_or("").to_string(), it.next().unwrap_or("").to_string()]
        })
        .collect()
}

/// `/data-cmd="([^" ]+)"\]/.exec(sel)`: the command a button's selector names.
fn data_cmd(sel: &str) -> Option<&str> {
    const KEY: &str = "data-cmd=\"";
    let mut from = 0;
    while let Some(i) = sel.get(from..)?.find(KEY) {
        let start = from + i + KEY.len();
        let rest = sel.get(start..)?;
        let n = rest.find(['"', ' ']).unwrap_or(rest.len());
        if n > 0 && rest.get(n..).is_some_and(|r| r.starts_with("\"]")) {
            return rest.get(..n);
        }
        from += i + 1;
    }
    None
}

/// One of input-cadcraft.js `COMMANDS` as `labelPairs` reads it.
#[derive(Clone, Debug, Default)]
pub struct CommandBtn {
    pub sel: Option<String>,
    pub label: String,
}

/// `labelPairs()`: every `[command, label key]` pair: the toolbar's and menus' first (their label is the one shown beside the
/// English name), then the menu styles'. The Walls toolbar's short words are left out of the first part (a wall tool keeps its
/// full name from the menu styles); a button that runs a name with an option (`ARC 3P`) names no command.
pub fn label_pairs(commands: &[CommandBtn]) -> Vec<[String; 2]> {
    let mut out: Vec<[String; 2]> = ui_labels().into_iter().filter(|p| !p[1].starts_with("plan2d.walls.btn.")).collect();
    for c in commands {
        if let Some(m) = data_cmd(c.sel.as_deref().unwrap_or("")) {
            out.push([m.to_string(), c.label.clone()]);
        }
    }
    out
}
