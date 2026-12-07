//! Stored tables and face topology from HEC-RAS beta build 0.1.0.5048.
use super::{
    encoding::map_error,
    families::{FamilyDataset, FamilyInventory, ReadFamily},
    metadata::{typed_attribute, MetadataValue},
    stored::{self, StoredDataset, StoredValues},
    Dataspace, NumericKind, ReadOnlyHdfSession, Slice,
};
use crate::{
    capability::{absent_ok, error_to_capability},
    Capability, Error, ErrorKind, Result, UnsupportedCode,
};

const MESHES: &str = "Geometry/2D Flow Areas";
const OUTPUT_BLOCKS: &str = "Results/Output Blocks";
const TABLES: &[&str] = &[
    "Boundary Conditions/BC Lines/Attributes",
    "Boundary Conditions/BC Lines/Payloads/Payloads",
    "Boundary Conditions/BC Lines/Payloads/Time Series Definitions",
    "Geometry/2D Flow Areas/Attributes",
    "Geometry/Culverts/Barrel Types/Attributes",
    "Geometry/Culverts/Barrels/Attributes",
    "Geometry/Culverts/Opening Types/Attributes",
    "Geometry/Mesh Topology/Arc Attributes",
    "Geometry/Mesh Topology/Control Point Attributes",
    "Geometry/Prepare Summary/Prepare Log (Structure)",
    "Results/Compute Summary/Compute Log (Structure)",
];
const SIGNATURES: &[&str] = &[
    "Property Tables/Signature/NValues/Classifications/Inputs",
    "Property Tables/Signature/Terrain/Inputs",
];

fn plain(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\'])
}

fn schema(reason: impl Into<String>) -> Error {
    Error::unsupported(UnsupportedCode::Schema, reason)
}

impl ReadOnlyHdfSession {
    fn require_ras8_layout(&self, max_bytes: usize) -> Result<()> {
        self.file.group(OUTPUT_BLOCKS).map_err(map_error)?;
        let attrs = self
            .file
            .group("Plan Data")
            .map_err(map_error)?
            .raw_attributes()
            .map_err(map_error)?;
        let version = attrs
            .iter()
            .find(|a| a.message().name == "Software Version")
            .ok_or_else(|| schema("Ras8 result has no Plan Data Software Version"))?;
        stored::budget(version.message().raw_data.len(), max_bytes)?;
        let version = typed_attribute(version)?;
        if !matches!(
            version.value,
            MetadataValue::Strings(ref v) if v.len() == 1 && v[0] == "0.1.0.5048-dev"
        ) {
            return Err(schema("unqualified Ras8 Plan Data Software Version"));
        }
        let time = self.numeric_capability("Results/Output Blocks/Base Output/Time")?;
        if !time.capability.is_supported()
            || time.kind != Some(NumericKind::F64)
            || !matches!(time.shape.as_slice(), [_])
        {
            return Err(schema("unqualified Ras8 Base Output Time layout"));
        }
        Ok(())
    }

    fn ras8_table(&self, path: &str, max_bytes: usize) -> Result<StoredDataset> {
        let ds = self.file.dataset(path).map_err(map_error)?;
        if !matches!(ds.dtype(), hdf5_reader::Datatype::Compound { .. })
            || !matches!(Dataspace::of_dataset(&ds)?, Dataspace::Simple(ref dims) if dims.len() == 1)
        {
            return Err(schema(format!(
                "{path}: expected a rank-one Ras8 compound table"
            )));
        }
        stored::descriptor(self, path, max_bytes)
    }

    pub(super) fn ras8_inventory(&self, max_bytes: usize) -> Result<FamilyInventory> {
        let mut inventory = FamilyInventory {
            family: ReadFamily::Ras8Results,
            capability: Capability::Supported,
            datasets: Vec::new(),
            groups: Vec::new(),
        };
        if absent_ok(self.file.group(OUTPUT_BLOCKS).map_err(map_error))?.is_none() {
            inventory.capability = Capability::unavailable("Ras8 Output Blocks group absent");
            return Ok(inventory);
        }
        if let Err(error) = self.require_ras8_layout(max_bytes) {
            inventory.capability = error_to_capability(error)?;
            return Ok(inventory);
        }
        let mut paths: Vec<_> = TABLES.iter().map(|p| (*p).to_owned()).collect();
        if let Some(meshes) = absent_ok(self.group_members(MESHES))? {
            paths.extend(
                meshes
                    .groups
                    .iter()
                    .filter(|mesh| plain(mesh))
                    .flat_map(|mesh| {
                        SIGNATURES
                            .iter()
                            .map(move |p| format!("{MESHES}/{mesh}/{p}"))
                    }),
            );
        }
        paths.sort_unstable();
        for path in paths {
            if !self.has_dataset(&path)? {
                continue;
            }
            let stored = match self.ras8_table(&path, max_bytes) {
                Ok(d) => d,
                Err(error) => stored::refused_descriptor(self, &path, error_to_capability(error)?)?,
            };
            inventory.datasets.push(FamilyDataset {
                stored,
                role: "stored_table".into(),
                domain: "ras8_results".into(),
                time_group: None,
                identity_table: None,
                locations: Vec::new(),
                names: Vec::new(),
                geometry_locations: Vec::new(),
                geometry_link: Capability::unavailable("no geometry link for this table"),
                stored_location_ids: None,
                time_of_extreme_row: None,
            });
        }
        if inventory.datasets.is_empty() {
            inventory.capability = Capability::unavailable("no known Ras8 compound tables");
        }
        Ok(inventory)
    }

    pub(super) fn ras8_read(
        &self,
        path: &str,
        slices: Option<&[Slice]>,
        metadata_max_bytes: usize,
        max_bytes: usize,
    ) -> Result<StoredValues> {
        let mesh_signature = path
            .strip_prefix("Geometry/2D Flow Areas/")
            .and_then(|p| p.split_once('/'))
            .is_some_and(|(mesh, suffix)| plain(mesh) && SIGNATURES.contains(&suffix));
        if !TABLES.contains(&path) && !mesh_signature {
            return Err(Error::new(
                ErrorKind::InvalidRequest,
                "dataset path outside Ras8 family",
            ));
        }
        self.require_ras8_layout(metadata_max_bytes)?;
        let d = self.ras8_table(path, metadata_max_bytes.min(max_bytes))?;
        stored::read(self, &d, slices, max_bytes)
    }
}

#[cfg(feature = "mesh")]
mod face_lines;
