//! Reader for `fast-unsteady-campaign-pack/v1` files: one HDF5 file holding
//! `N` storms' peak 2D envelopes as `[N_storms, N_cells]` float32 matrices
//! under `Campaign/2D Flow Areas/<area>/`, per-storm metadata under
//! `Campaign/Storms/`, and one shared mesh geometry — embedded, or reached
//! through an external link at `Geometry` (see `external_links.rs`).
//!
//! The matrices are plain datasets, so every generic reader already works;
//! this module adds the pack-level contract: schema recognition, storm and
//! area inventory from metadata only, and matrix reads that prove the
//! stored encoding is the pack's float32 `[storms, cells]` layout before
//! reading. Values are exactly the generic readers' values.
use super::metadata::MetadataValue;
use super::{NumericArray, NumericKind, NumericValues, ReadOnlyHdfSession};
use crate::{Error, ErrorKind, Reported, Result, UnsupportedCode};

/// Root `Schema` attribute value of a campaign pack.
pub const CAMPAIGN_PACK_SCHEMA: &str = "fast-unsteady-campaign-pack/v1";
/// Group holding the storm table and the per-area matrices.
pub const CAMPAIGN_ROOT: &str = "Campaign";
/// Matrix variables the pack writer stores, in writer order. The speed
/// matrix is present only when every storm stored one.
pub const CAMPAIGN_VARIABLES: &[&str] = &[
    "Maximum Water Surface",
    "Maximum Water Surface Time",
    "Maximum Depth",
    "Maximum Incident Face Speed",
];

/// One storm row of `Campaign/Storms`, in stored (storm-index) order.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CampaignStorm {
    pub storm_index: i32,
    pub plan: String,
    pub rain_scale: f64,
    pub exit_code: i32,
    pub wall_seconds: f64,
}

/// One 2D flow area of a pack: its cell count and the matrix variables
/// stored for it, in stored order.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CampaignArea {
    pub name: String,
    pub n_cells: u64,
    pub variables: Vec<String>,
}

/// A campaign pack's inventory: root metadata, storm table and per-area
/// matrix shapes. No matrix values are read.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CampaignPackInfo {
    pub schema: String,
    pub producer: Option<String>,
    pub storm_count: u64,
    /// Stored `Geometry Mode` (`minimal-embedded`, `external-link`, `none`).
    pub geometry_mode: Option<String>,
    /// Stored external-link target of `Geometry`, when the writer recorded one.
    pub shared_geometry_path: Option<String>,
    pub areas: Vec<CampaignArea>,
    pub storms: Vec<CampaignStorm>,
}

fn corrupt<T>(reason: impl Into<String>) -> Result<Reported<T>> {
    Ok(Reported::corrupt(reason.into()))
}

/// One text attribute of a group: `Ok(None)` when absent or not stored as
/// text. A present but unprovable or damaged value keeps its own status.
fn text_attr(
    attrs: &[super::metadata::TypedAttribute],
    name: &str,
) -> Option<Result<Option<String>>> {
    let attr = attrs.iter().find(|a| a.name == name)?;
    Some(match &attr.value {
        MetadataValue::Strings(values) => Ok(values.first().cloned()),
        MetadataValue::Unsupported { code, reason } => {
            Err(Error::unsupported(*code, format!("{name}: {reason}")))
        }
        MetadataValue::Corrupt { reason } => {
            Err(Error::new(ErrorKind::Corrupt, format!("{name}: {reason}")))
        }
        _ => Ok(None),
    })
}

fn signed_attr(attrs: &[super::metadata::TypedAttribute], name: &str) -> Option<i64> {
    attrs
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| match &a.value {
            MetadataValue::Signed(values) => values.first().copied(),
            _ => None,
        })
}

fn i32_column(values: NumericValues, path: &str) -> std::result::Result<Vec<i32>, String> {
    match values {
        NumericValues::I32(v) => Ok(v),
        _ => Err(format!("{path}: stored values are not int32")),
    }
}

fn f64_column(values: NumericValues, path: &str) -> std::result::Result<Vec<f64>, String> {
    match values {
        NumericValues::F64(v) => Ok(v),
        _ => Err(format!("{path}: stored values are not float64")),
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != ".."
}

impl ReadOnlyHdfSession {
    /// Inventory of a `fast-unsteady-campaign-pack/v1` file, or
    /// `Unavailable` when the root `Schema` attribute does not name the
    /// pack schema. A file that claims the schema but stores a damaged or
    /// inconsistent pack layout is `Corrupt`; host errors propagate.
    /// `max_bytes` bounds each storm-metadata column and the summed stored
    /// attributes of each group it reads, as in the other metadata readers:
    /// over budget is `Unsupported(ResourceLimit)`. Matrix values are not read.
    pub fn campaign_pack_info(&self, max_bytes: usize) -> Result<Reported<CampaignPackInfo>> {
        match self.read_campaign_pack_info(max_bytes) {
            Err(e) if e.code == Some(UnsupportedCode::ResourceLimit) => Ok(Reported::unsupported(
                UnsupportedCode::ResourceLimit,
                e.message,
            )),
            result => result,
        }
    }

    fn read_campaign_pack_info(&self, max_bytes: usize) -> Result<Reported<CampaignPackInfo>> {
        let root_attrs = self.typed_group_attributes_bounded("/", max_bytes)?;
        let schema = match text_attr(&root_attrs, "Schema") {
            Some(result) => match result? {
                Some(schema) => schema,
                None => return Ok(Reported::unavailable("root Schema attribute is not text")),
            },
            None => {
                return Ok(Reported::unavailable(
                    "no root Schema attribute: not a campaign pack",
                ))
            }
        };
        if schema != CAMPAIGN_PACK_SCHEMA {
            return Ok(Reported::unavailable(format!(
                "root Schema is '{schema}', not '{CAMPAIGN_PACK_SCHEMA}'"
            )));
        }
        let producer = text_attr(&root_attrs, "Producer").transpose()?.flatten();
        let geometry_mode = text_attr(&root_attrs, "Geometry Mode")
            .transpose()?
            .flatten();
        let shared_geometry_path = text_attr(&root_attrs, "Shared Geometry Path")
            .transpose()?
            .flatten();
        let declared_storms = signed_attr(&root_attrs, "Storm Count");

        let storms_root = format!("{CAMPAIGN_ROOT}/Storms");
        let column = |name: &str| -> Result<std::result::Result<NumericArray, String>> {
            let path = format!("{storms_root}/{name}");
            match self.read_numeric_bounded(&path, None, max_bytes) {
                Ok(array) => Ok(Ok(array)),
                Err(e) if e.kind == ErrorKind::NotFound => {
                    Ok(Err(format!("{path}: storm column absent")))
                }
                Err(e) => Err(e),
            }
        };
        let (indices, rain, exits, wall) = match (
            column("Storm Index")?,
            column("Rain Scale")?,
            column("Exit Code")?,
            column("Wall Seconds")?,
        ) {
            (Ok(i), Ok(r), Ok(e), Ok(w)) => (i, r, e, w),
            (Err(reason), ..)
            | (_, Err(reason), ..)
            | (_, _, Err(reason), _)
            | (_, _, _, Err(reason)) => {
                return corrupt(reason);
            }
        };
        let plan_path = format!("{storms_root}/Plan");
        if let Some(plans) = self.dataset_at(&plan_path)? {
            if plans.raw_byte_len().map_err(super::map_error)? > max_bytes {
                return Err(Error::unsupported(
                    UnsupportedCode::ResourceLimit,
                    format!("{plan_path}: byte budget exceeded"),
                ));
            }
        }
        let plans = match self.read_strings(&plan_path) {
            Ok(plans) => plans,
            Err(e) if e.kind == ErrorKind::NotFound => {
                return corrupt(format!("{storms_root}/Plan: storm column absent"));
            }
            Err(e) => return Err(e),
        };
        let (indices, rain, exits, wall) = match (
            i32_column(indices.values, "Storm Index"),
            f64_column(rain.values, "Rain Scale"),
            i32_column(exits.values, "Exit Code"),
            f64_column(wall.values, "Wall Seconds"),
        ) {
            (Ok(i), Ok(r), Ok(e), Ok(w)) => (i, r, e, w),
            (Err(reason), ..)
            | (_, Err(reason), ..)
            | (_, _, Err(reason), _)
            | (_, _, _, Err(reason)) => {
                return corrupt(reason);
            }
        };
        let n_storms = indices.len();
        if rain.len() != n_storms
            || exits.len() != n_storms
            || wall.len() != n_storms
            || plans.len() != n_storms
        {
            return corrupt("Campaign/Storms columns have different lengths");
        }
        if let Some(declared) = declared_storms {
            if declared < 0 || declared as usize != n_storms {
                return corrupt(format!(
                    "root Storm Count is {declared} but Campaign/Storms stores {n_storms} rows"
                ));
            }
        }
        let storms: Vec<CampaignStorm> = (0..n_storms)
            .map(|i| CampaignStorm {
                storm_index: indices[i],
                plan: plans[i].clone(),
                rain_scale: rain[i],
                exit_code: exits[i],
                wall_seconds: wall[i],
            })
            .collect();

        let areas_root = format!("{CAMPAIGN_ROOT}/2D Flow Areas");
        let area_names = match self.group_members(&areas_root) {
            Ok(members) => members.groups,
            Err(e) if e.kind == ErrorKind::NotFound => {
                return corrupt(format!("{areas_root}: pack stores no 2D flow areas"));
            }
            Err(e) => return Err(e),
        };
        let campaign_attrs = self.typed_group_attributes_bounded(CAMPAIGN_ROOT, max_bytes)?;
        if let Some(attr) = campaign_attrs.iter().find(|a| a.name == "2D Flow Areas") {
            if let MetadataValue::Strings(declared) = &attr.value {
                let mut declared = declared.clone();
                let mut stored = area_names.clone();
                declared.sort();
                stored.sort();
                if declared != stored {
                    return corrupt(
                        "Campaign '2D Flow Areas' attribute disagrees with the stored area groups",
                    );
                }
            }
        }

        let mut areas = Vec::with_capacity(area_names.len());
        for name in &area_names {
            let area_root = format!("{areas_root}/{name}");
            let variables = self.group_members(&area_root)?.datasets;
            if variables.is_empty() {
                return corrupt(format!("{area_root}: area stores no matrices"));
            }
            let mut shape: Option<Vec<u64>> = None;
            for variable in &variables {
                let capability = self.numeric_capability(&format!("{area_root}/{variable}"))?;
                if capability.shape.len() != 2 {
                    return corrupt(format!(
                        "{area_root}/{variable}: matrix shape {:?} is not [storms, cells]",
                        capability.shape
                    ));
                }
                match &shape {
                    None => shape = Some(capability.shape),
                    Some(expected) if *expected != capability.shape => {
                        return corrupt(format!(
                            "{area_root}/{variable}: matrix shape {:?} disagrees with {:?}",
                            capability.shape, expected
                        ));
                    }
                    _ => {}
                }
            }
            let shape = shape.expect("variables is not empty");
            if shape[0] as usize != n_storms {
                return corrupt(format!(
                    "{area_root}: matrices store {} storm rows, Campaign/Storms stores {n_storms}",
                    shape[0]
                ));
            }
            areas.push(CampaignArea {
                name: name.clone(),
                n_cells: shape[1],
                variables,
            });
        }

        Ok(Reported::supported(CampaignPackInfo {
            schema,
            producer,
            storm_count: n_storms as u64,
            geometry_mode,
            shared_geometry_path,
            areas,
            storms,
        }))
    }

    /// One `[N_storms, N_cells]` float32 matrix of a campaign pack, read
    /// with the generic numeric reader after proving the stored layout is
    /// the pack's: rank 2 and float32. `max_bytes` bounds the decoded
    /// matrix, as in [`Self::read_numeric_bounded`].
    pub fn read_campaign_matrix(
        &self,
        area: &str,
        variable: &str,
        max_bytes: usize,
    ) -> Result<NumericArray> {
        if !valid_name(area) || !valid_name(variable) {
            return Err(Error::new(
                ErrorKind::InvalidRequest,
                "campaign area and variable must be single path components",
            ));
        }
        let path = format!("{CAMPAIGN_ROOT}/2D Flow Areas/{area}/{variable}");
        let capability = self.numeric_capability(&path)?;
        if capability.kind != Some(NumericKind::F32) || capability.shape.len() != 2 {
            return Err(Error::unsupported(
                UnsupportedCode::Schema,
                format!(
                    "{path}: not a float32 [storms, cells] campaign matrix \
                     (kind {:?}, shape {:?})",
                    capability.kind, capability.shape
                ),
            ));
        }
        self.read_numeric_bounded(&path, None, max_bytes)
    }

    /// The `Maximum Water Surface` matrix of one area: the per-storm peak
    /// water surface elevation of every cell, `[N_storms, N_cells]` float32.
    pub fn read_campaign_max_wse(&self, area: &str, max_bytes: usize) -> Result<NumericArray> {
        self.read_campaign_matrix(area, "Maximum Water Surface", max_bytes)
    }
}
