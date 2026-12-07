use super::*;
use crate::{
    hdf::{metadata_proof, reader::Dataset, NumericValues},
    mesh::PackedLines,
};

fn topology(reason: impl Into<String>) -> Error {
    Error::new(ErrorKind::StructuralTopology, reason)
}

fn resource_limit() -> Error {
    Error::unsupported(
        UnsupportedCode::ResourceLimit,
        "Ras8 face lines exceed the byte budget",
    )
}

fn spans(
    dataset: &Dataset,
    faces: u64,
    max_bytes: usize,
) -> Result<std::sync::Arc<[hdf5_reader::RawAttribute]>> {
    let bytes = faces
        .checked_mul(8)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(resource_limit)?;
    stored::budget(bytes, max_bytes)?;
    dataset.raw_attributes().map_err(map_error)
}

fn span_values<'a>(
    attrs: &'a [hdf5_reader::RawAttribute],
    name: &str,
    faces: u64,
) -> Result<&'a [[u8; 4]]> {
    let raw = attrs
        .iter()
        .find(|a| a.message().name == name)
        .ok_or_else(|| topology(format!("Face Internal Points: missing {name} attribute")))?;
    let msg = raw.message();
    let datatype = metadata_proof::proof(raw.raw_datatype())?;
    let (values, remainder) = msg.raw_data.as_chunks::<4>();
    if datatype.width != 4
        || !matches!(
            datatype.kind,
            metadata_proof::Kind::Integer {
                signed: true,
                big: false
            }
        )
        || !matches!(Dataspace::from_message(&msg.dataspace), Dataspace::Simple(dims) if dims == [faces])
        || values.len() as u64 != faces
        || !remainder.is_empty()
    {
        return Err(topology(format!(
            "Face Internal Points: {name} must have one int32 per face"
        )));
    }
    Ok(values)
}

impl ReadOnlyHdfSession {
    /// Every face of a named Ras8 mesh in stored order, with both node endpoints
    /// and the interior vertices. The file build, table types, adjacency, node
    /// indexes and interior spans are checked before packing any output.
    pub fn read_ras8_face_lines(&self, area: &str, max_bytes: usize) -> Result<PackedLines> {
        if !plain(area) {
            return Err(Error::new(
                ErrorKind::InvalidRequest,
                "mesh name must be one group component",
            ));
        }
        self.require_ras8_layout(max_bytes)?;
        let root = format!("{MESHES}/{area}");
        let face_path = format!("{root}/Face Data");
        let node_path = format!("{root}/Node Coordinates");
        let points_path = format!("{root}/Face Internal Points");
        let rows = |path: &str, kind, columns| -> Result<u64> {
            let cap = self.numeric_capability(path)?;
            match cap.shape.as_slice() {
                [n, width]
                    if cap.capability.is_supported()
                        && cap.kind == Some(kind)
                        && *width == columns =>
                {
                    Ok(*n)
                }
                _ => Err(topology(format!(
                    "{path}: expected {kind:?} with {columns} columns"
                ))),
            }
        };
        let cells = rows(&format!("{root}/Cell Coordinates"), NumericKind::F64, 2)?;
        let faces = rows(&face_path, NumericKind::I32, 4)?;
        rows(&node_path, NumericKind::F64, 2)?;
        rows(&points_path, NumericKind::F64, 2)?;
        let internal = self.file.dataset(&points_path).map_err(map_error)?;
        let attrs = spans(&internal, faces, max_bytes)?;
        let starts = span_values(&attrs, "Start", faces)?;
        let counts = span_values(&attrs, "Count", faces)?;
        let numeric_budget = max_bytes - starts.len() * 8; // Checked by spans().
        let mut arrays = self
            .read_numeric_batch_bounded(&[&face_path, &node_path, &points_path], numeric_budget)?
            .into_iter()
            .map(|(_, a)| a.values);
        let (
            Some(NumericValues::I32(data)),
            Some(NumericValues::F64(nodes)),
            Some(NumericValues::F64(points)),
        ) = (arrays.next(), arrays.next(), arrays.next())
        else {
            return Err(topology("Ras8 face table types changed within session"));
        };
        let (data, face_tail) = data.as_chunks::<4>();
        let (nodes, node_tail) = nodes.as_chunks::<2>();
        let (points, point_tail) = points.as_chunks::<2>();
        if !face_tail.is_empty()
            || !node_tail.is_empty()
            || !point_tail.is_empty()
            || data.len() as u64 != faces
        {
            return Err(topology("Ras8 face table size disagrees with its shape"));
        }
        let cell_index = |i| u64::try_from(i).is_ok_and(|i| i < cells);
        let node_index = |i| usize::try_from(i).is_ok_and(|i| i < nodes.len());
        let faces_and_spans = || {
            data.iter().zip(
                starts
                    .iter()
                    .zip(counts)
                    .map(|(&s, &c)| (i32::from_le_bytes(s), i32::from_le_bytes(c))),
            )
        };
        let mut vertices = data.len().checked_mul(2).ok_or_else(resource_limit)?;
        for (face, (&[a, b, start_node, end_node], (start, count))) in faces_and_spans().enumerate()
        {
            let valid_span = usize::try_from(start)
                .ok()
                .zip(usize::try_from(count).ok())
                .and_then(|(s, c)| s.checked_add(c))
                .is_some_and(|end| end <= points.len());
            if !cell_index(a)
                || (b != -1 && !cell_index(b))
                || !node_index(start_node)
                || !node_index(end_node)
                || !valid_span
            {
                return Err(topology(format!(
                    "{root}: invalid cell, node or interior span at face {face}"
                )));
            }
            vertices = vertices
                .checked_add(count as usize)
                .ok_or_else(resource_limit)?;
        }
        let output_bytes = vertices
            .checked_add(data.len())
            .and_then(|n| n.checked_mul(16))
            .and_then(|n| n.checked_add(8))
            .ok_or_else(resource_limit)?;
        stored::budget(output_bytes, max_bytes.min(isize::MAX as usize))?;
        let mut lines = PackedLines {
            coordinates: Vec::with_capacity(vertices),
            offsets: Vec::with_capacity(data.len() + 1),
            face_ids: Vec::with_capacity(data.len()),
        };
        lines.offsets.push(0);
        for (face, (&[_, _, a, b], (start, count))) in faces_and_spans().enumerate() {
            let start = start as usize;
            lines.coordinates.push(nodes[a as usize]);
            lines
                .coordinates
                .extend_from_slice(&points[start..start + count as usize]);
            lines.coordinates.push(nodes[b as usize]);
            lines.offsets.push(lines.coordinates.len() as u64);
            lines.face_ids.push(face as i64);
        }
        Ok(lines)
    }
}
