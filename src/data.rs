use pyo3::buffer::PyBuffer;
use pyo3::prelude::*;

use crate::error::PlotLineError;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        let clamped = alpha.clamp(0.0, 1.0);
        let a = ((self.a as f32) * clamped).round() as u8;
        Self { a, ..self }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn alpha_f32(self) -> f32 {
        self.a as f32 / 255.0
    }
}

pub fn parse_color(obj: Option<&Bound<'_, PyAny>>, default: Rgba) -> Result<Rgba, PlotLineError> {
    let Some(val) = obj else {
        return Ok(default);
    };
    if val.is_none() {
        return Ok(default);
    }
    if let Ok((r, g, b, a)) = val.extract::<(u8, u8, u8, u8)>() {
        return Ok(Rgba::new(r, g, b, a));
    }
    if let Ok((r, g, b)) = val.extract::<(u8, u8, u8)>() {
        return Ok(Rgba::new(r, g, b, 255));
    }
    if let Ok(s) = val.extract::<String>() {
        return parse_hex_color(&s);
    }
    Err(PlotLineError::Plot(
        "color must be '#RRGGBB' string or RGB/RGBA tuple".into(),
    ))
}

pub fn parse_hex_color(s: &str) -> Result<Rgba, PlotLineError> {
    let hex = s.trim().trim_start_matches('#');
    match hex.len() {
        6 => Ok(Rgba::new(
            parse_hex_byte(&hex[0..2], s)?,
            parse_hex_byte(&hex[2..4], s)?,
            parse_hex_byte(&hex[4..6], s)?,
            255,
        )),
        8 => Ok(Rgba::new(
            parse_hex_byte(&hex[0..2], s)?,
            parse_hex_byte(&hex[2..4], s)?,
            parse_hex_byte(&hex[4..6], s)?,
            parse_hex_byte(&hex[6..8], s)?,
        )),
        3 => Ok(Rgba::new(
            parse_hex_nibble(&hex[0..1], s)?,
            parse_hex_nibble(&hex[1..2], s)?,
            parse_hex_nibble(&hex[2..3], s)?,
            255,
        )),
        _ => Err(PlotLineError::Plot(format!("invalid hex color '{s}'"))),
    }
}

fn parse_hex_byte(pair: &str, raw: &str) -> Result<u8, PlotLineError> {
    u8::from_str_radix(pair, 16)
        .map_err(|_| PlotLineError::Plot(format!("invalid hex color '{raw}'")))
}

fn parse_hex_nibble(ch: &str, raw: &str) -> Result<u8, PlotLineError> {
    let d = u8::from_str_radix(ch, 16)
        .map_err(|_| PlotLineError::Plot(format!("invalid hex color '{raw}'")))?;
    Ok(d * 17)
}

pub enum NumericArray {
    F64Buf(PyBuffer<f64>),
    F32Buf(PyBuffer<f32>),
    I64Buf(PyBuffer<i64>),
    Owned(Vec<f64>),
}

impl NumericArray {
    pub fn from_py(py: Python<'_>, obj: &Bound<'_, PyAny>) -> Result<Self, PlotLineError> {
        if let Ok(buf) = PyBuffer::<f64>::get(obj) {
            return buffer_1d_f64(py, buf);
        }
        if let Ok(buf) = PyBuffer::<f32>::get(obj) {
            return buffer_1d_f32(py, buf);
        }
        if let Ok(buf) = PyBuffer::<i64>::get(obj) {
            return buffer_1d_i64(py, buf);
        }
        let vec = obj
            .extract::<Vec<f64>>()
            .map_err(|_| PlotLineError::Data("expected 1D numeric array or sequence".into()))?;
        Ok(Self::Owned(vec))
    }

    pub fn len(&self) -> usize {
        match self {
            Self::F64Buf(b) => b.item_count(),
            Self::F32Buf(b) => b.item_count(),
            Self::I64Buf(b) => b.item_count(),
            Self::Owned(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn as_f64_slice(&self) -> Option<&[f64]> {
        match self {
            Self::F64Buf(b) => {
                // SAFETY: PyBuffer holds an active Py_buffer pin and is verified C-contiguous.
                Some(unsafe { b.as_slice_ptr().expect("contiguous f64 buffer").as_ref() })
            }
            Self::Owned(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    pub fn get(&self, idx: usize) -> f64 {
        match self {
            Self::F64Buf(b) => {
                let slice = unsafe { b.as_slice_ptr().expect("contiguous f64").as_ref() };
                slice[idx]
            }
            Self::F32Buf(b) => {
                let slice = unsafe { b.as_slice_ptr().expect("contiguous f32").as_ref() };
                slice[idx] as f64
            }
            Self::I64Buf(b) => {
                let slice = unsafe { b.as_slice_ptr().expect("contiguous i64").as_ref() };
                slice[idx] as f64
            }
            Self::Owned(v) => v[idx],
        }
    }

    pub fn for_each(&self, mut f: impl FnMut(usize, f64)) {
        match self {
            Self::F64Buf(b) => {
                // SAFETY: PyBuffer holds an active Py_buffer pin and is verified C-contiguous.
                let slice = unsafe { b.as_slice_ptr().expect("contiguous f64 buffer").as_ref() };
                for (i, &v) in slice.iter().enumerate() {
                    f(i, v);
                }
            }
            Self::F32Buf(b) => {
                let slice = unsafe { b.as_slice_ptr().expect("contiguous f32 buffer").as_ref() };
                for (i, &v) in slice.iter().enumerate() {
                    f(i, v as f64);
                }
            }
            Self::I64Buf(b) => {
                let slice = unsafe { b.as_slice_ptr().expect("contiguous i64 buffer").as_ref() };
                for (i, &v) in slice.iter().enumerate() {
                    f(i, v as f64);
                }
            }
            Self::Owned(v) => {
                for (i, &val) in v.iter().enumerate() {
                    f(i, val);
                }
            }
        }
    }

    pub fn min_max(&self) -> Option<(f64, f64)> {
        let mut min_v = f64::INFINITY;
        let mut max_v = f64::NEG_INFINITY;
        let mut any = false;
        self.for_each(|_, v| {
            if v.is_finite() {
                any = true;
                if v < min_v {
                    min_v = v;
                }
                if v > max_v {
                    max_v = v;
                }
            }
        });
        any.then_some((min_v, max_v))
    }
}

fn check_1d_dims(dims: usize) -> Result<(), PlotLineError> {
    if dims != 1 {
        return Err(PlotLineError::Data(format!(
            "expected 1D array, got {dims}D"
        )));
    }
    Ok(())
}

fn buffer_1d_f64(py: Python<'_>, buf: PyBuffer<f64>) -> Result<NumericArray, PlotLineError> {
    check_1d_dims(buf.dimensions())?;
    if buf.is_c_contiguous() {
        return Ok(NumericArray::F64Buf(buf));
    }
    let mut out = vec![0.0_f64; buf.item_count()];
    buf.copy_to_slice(py, &mut out)
        .map_err(|e| PlotLineError::Data(format!("failed to copy array buffer: {e}")))?;
    Ok(NumericArray::Owned(out))
}

fn buffer_1d_f32(py: Python<'_>, buf: PyBuffer<f32>) -> Result<NumericArray, PlotLineError> {
    check_1d_dims(buf.dimensions())?;
    if buf.is_c_contiguous() {
        return Ok(NumericArray::F32Buf(buf));
    }
    let mut tmp = vec![0.0_f32; buf.item_count()];
    buf.copy_to_slice(py, &mut tmp)
        .map_err(|e| PlotLineError::Data(format!("failed to copy array buffer: {e}")))?;
    Ok(NumericArray::Owned(
        tmp.into_iter().map(f64::from).collect(),
    ))
}

fn buffer_1d_i64(py: Python<'_>, buf: PyBuffer<i64>) -> Result<NumericArray, PlotLineError> {
    check_1d_dims(buf.dimensions())?;
    if buf.is_c_contiguous() {
        return Ok(NumericArray::I64Buf(buf));
    }
    let mut tmp = vec![0_i64; buf.item_count()];
    buf.copy_to_slice(py, &mut tmp)
        .map_err(|e| PlotLineError::Data(format!("failed to copy array buffer: {e}")))?;
    Ok(NumericArray::Owned(
        tmp.into_iter().map(|v| v as f64).collect(),
    ))
}

pub enum MatrixStorage {
    F64Buf(PyBuffer<f64>),
    F32Buf(PyBuffer<f32>),
    I64Buf(PyBuffer<i64>),
    Owned(Vec<f64>),
}

pub struct Matrix2D {
    pub rows: usize,
    pub cols: usize,
    pub storage: MatrixStorage,
}

impl Matrix2D {
    pub fn from_py(py: Python<'_>, obj: &Bound<'_, PyAny>) -> Result<Self, PlotLineError> {
        if let Ok(buf) = PyBuffer::<f64>::get(obj) {
            return matrix_from_f64(py, buf);
        }
        if let Ok(buf) = PyBuffer::<f32>::get(obj) {
            return matrix_from_f32(py, buf);
        }
        if let Ok(buf) = PyBuffer::<i64>::get(obj) {
            return matrix_from_i64(py, buf);
        }
        let nested = obj.extract::<Vec<Vec<f64>>>().map_err(|_| {
            PlotLineError::Data("heatmap expects a 2D numeric array or list".into())
        })?;
        let rows = nested.len();
        let cols = nested.first().map_or(0, Vec::len);
        if rows == 0 || cols == 0 {
            return Err(PlotLineError::Data("heatmap matrix cannot be empty".into()));
        }
        let mut flat = Vec::with_capacity(rows * cols);
        for row in nested {
            if row.len() != cols {
                return Err(PlotLineError::Data(
                    "heatmap rows must have equal length".into(),
                ));
            }
            flat.extend(row);
        }
        Ok(Self {
            rows,
            cols,
            storage: MatrixStorage::Owned(flat),
        })
    }

    pub fn min_max(&self) -> Result<(f64, f64), PlotLineError> {
        let mut min_v = f64::INFINITY;
        let mut max_v = f64::NEG_INFINITY;
        let mut any = false;
        self.for_each_row_major(|_, _, v| {
            if v.is_finite() {
                any = true;
                if v < min_v {
                    min_v = v;
                }
                if v > max_v {
                    max_v = v;
                }
            }
        });
        if !any {
            return Err(PlotLineError::Data(
                "heatmap matrix contains no finite values".into(),
            ));
        }
        Ok((min_v, max_v))
    }

    pub fn for_each_row_major(&self, mut f: impl FnMut(usize, usize, f64)) {
        let cols = self.cols;
        match &self.storage {
            MatrixStorage::F64Buf(b) => {
                let slice = unsafe { b.as_slice_ptr().expect("contiguous 2D f64").as_ref() };
                for (idx, &v) in slice.iter().enumerate() {
                    f(idx / cols, idx % cols, v);
                }
            }
            MatrixStorage::F32Buf(b) => {
                let slice = unsafe { b.as_slice_ptr().expect("contiguous 2D f32").as_ref() };
                for (idx, &v) in slice.iter().enumerate() {
                    f(idx / cols, idx % cols, v as f64);
                }
            }
            MatrixStorage::I64Buf(b) => {
                let slice = unsafe { b.as_slice_ptr().expect("contiguous 2D i64").as_ref() };
                for (idx, &v) in slice.iter().enumerate() {
                    f(idx / cols, idx % cols, v as f64);
                }
            }
            MatrixStorage::Owned(v) => {
                for (idx, &val) in v.iter().enumerate() {
                    f(idx / cols, idx % cols, val);
                }
            }
        }
    }
}

fn check_2d_shape(shape: &[usize]) -> Result<(usize, usize), PlotLineError> {
    if shape.len() != 2 {
        return Err(PlotLineError::Data(format!(
            "heatmap expects 2D matrix, got {}D",
            shape.len()
        )));
    }
    if shape[0] == 0 || shape[1] == 0 {
        return Err(PlotLineError::Data("heatmap matrix cannot be empty".into()));
    }
    Ok((shape[0], shape[1]))
}

fn matrix_from_f64(py: Python<'_>, buf: PyBuffer<f64>) -> Result<Matrix2D, PlotLineError> {
    let (rows, cols) = check_2d_shape(buf.shape())?;
    if buf.is_c_contiguous() {
        return Ok(Matrix2D {
            rows,
            cols,
            storage: MatrixStorage::F64Buf(buf),
        });
    }
    let mut out = vec![0.0_f64; rows * cols];
    buf.copy_to_slice(py, &mut out)
        .map_err(|e| PlotLineError::Data(format!("failed to copy matrix buffer: {e}")))?;
    Ok(Matrix2D {
        rows,
        cols,
        storage: MatrixStorage::Owned(out),
    })
}

fn matrix_from_f32(py: Python<'_>, buf: PyBuffer<f32>) -> Result<Matrix2D, PlotLineError> {
    let (rows, cols) = check_2d_shape(buf.shape())?;
    if buf.is_c_contiguous() {
        return Ok(Matrix2D {
            rows,
            cols,
            storage: MatrixStorage::F32Buf(buf),
        });
    }
    let mut tmp = vec![0.0_f32; rows * cols];
    buf.copy_to_slice(py, &mut tmp)
        .map_err(|e| PlotLineError::Data(format!("failed to copy matrix buffer: {e}")))?;
    Ok(Matrix2D {
        rows,
        cols,
        storage: MatrixStorage::Owned(tmp.into_iter().map(f64::from).collect()),
    })
}

fn matrix_from_i64(py: Python<'_>, buf: PyBuffer<i64>) -> Result<Matrix2D, PlotLineError> {
    let (rows, cols) = check_2d_shape(buf.shape())?;
    if buf.is_c_contiguous() {
        return Ok(Matrix2D {
            rows,
            cols,
            storage: MatrixStorage::I64Buf(buf),
        });
    }
    let mut tmp = vec![0_i64; rows * cols];
    buf.copy_to_slice(py, &mut tmp)
        .map_err(|e| PlotLineError::Data(format!("failed to copy matrix buffer: {e}")))?;
    Ok(Matrix2D {
        rows,
        cols,
        storage: MatrixStorage::Owned(tmp.into_iter().map(|v| v as f64).collect()),
    })
}

pub fn compute_histogram(
    values: &NumericArray,
    bins: usize,
) -> Result<(Vec<f64>, Vec<f64>), PlotLineError> {
    if bins == 0 {
        return Err(PlotLineError::Data("bins must be >= 1".into()));
    }
    let Some((mut min_v, mut max_v)) = values.min_max() else {
        return Err(PlotLineError::Data(
            "histogram input has no finite values".into(),
        ));
    };
    if (max_v - min_v).abs() < f64::EPSILON {
        min_v -= 0.5;
        max_v += 0.5;
    }

    let span = max_v - min_v;
    let inv_width = bins as f64 / span;
    let mut counts = vec![0.0_f64; bins];

    values.for_each(|_, v| {
        if v.is_finite() {
            let idx = (((v - min_v) * inv_width).floor() as isize).clamp(0, (bins - 1) as isize);
            counts[idx as usize] += 1.0;
        }
    });

    let step = span / bins as f64;
    let edges: Vec<f64> = (0..=bins).map(|i| min_v + i as f64 * step).collect();
    Ok((edges, counts))
}

#[derive(Clone, Copy)]
pub enum Colormap {
    Viridis,
    Plasma,
    Gray,
}

impl Colormap {
    pub fn parse(name: &str) -> Result<Self, PlotLineError> {
        match name.trim().to_ascii_lowercase().as_str() {
            "viridis" => Ok(Self::Viridis),
            "plasma" => Ok(Self::Plasma),
            "gray" | "grey" => Ok(Self::Gray),
            _ => Err(PlotLineError::Data(format!(
                "unknown colormap '{name}'; expected 'viridis', 'plasma', or 'gray'"
            ))),
        }
    }

    pub fn sample(self, t: f64) -> Rgba {
        let u = t.clamp(0.0, 1.0);
        match self {
            Self::Gray => {
                let v = (u * 255.0).round() as u8;
                Rgba::new(v, v, v, 255)
            }
            Self::Viridis => sample_lut(&VIRIDIS_LUT, u),
            Self::Plasma => sample_lut(&PLASMA_LUT, u),
        }
    }
}

fn sample_lut(lut: &[[u8; 3]; 16], u: f64) -> Rgba {
    let pos = u * 15.0;
    let i0 = (pos.floor() as usize).min(14);
    let frac = pos - i0 as f64;
    let c0 = lut[i0];
    let c1 = lut[i0 + 1];
    let lerp =
        |a: u8, b: u8| -> u8 { ((a as f64) + ((b as f64) - (a as f64)) * frac).round() as u8 };
    Rgba::new(
        lerp(c0[0], c1[0]),
        lerp(c0[1], c1[1]),
        lerp(c0[2], c1[2]),
        255,
    )
}

const VIRIDIS_LUT: [[u8; 3]; 16] = [
    [68, 1, 84],
    [72, 24, 106],
    [71, 45, 123],
    [63, 66, 134],
    [54, 85, 140],
    [45, 103, 142],
    [37, 121, 142],
    [31, 138, 140],
    [33, 155, 136],
    [47, 172, 127],
    [73, 188, 114],
    [108, 203, 95],
    [149, 215, 71],
    [194, 223, 47],
    [234, 229, 28],
    [253, 231, 37],
];

const PLASMA_LUT: [[u8; 3]; 16] = [
    [13, 8, 135],
    [50, 5, 151],
    [83, 2, 163],
    [114, 1, 168],
    [144, 13, 164],
    [170, 35, 150],
    [192, 58, 131],
    [211, 81, 113],
    [227, 104, 95],
    [240, 128, 78],
    [249, 153, 62],
    [253, 179, 47],
    [252, 206, 37],
    [246, 231, 38],
    [240, 249, 33],
    [240, 249, 33],
];
