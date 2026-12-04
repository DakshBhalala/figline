mod data;
mod error;
mod figure;
mod pdf;
mod raster;
mod svg;
mod ticks;

use pyo3::prelude::*;

use crate::error::{DataError, PlotError, RenderError};
use crate::figure::{Axes, Figure};

#[pymodule]
fn _figline(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Figure>()?;
    m.add_class::<Axes>()?;

    m.add("PlotError", m.py().get_type::<PlotError>())?;
    m.add("DataError", m.py().get_type::<DataError>())?;
    m.add("RenderError", m.py().get_type::<RenderError>())?;

    Ok(())
}
