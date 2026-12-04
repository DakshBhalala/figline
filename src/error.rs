use std::fmt;

use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;

create_exception!(
    figline,
    PlotError,
    PyException,
    "Base exception for plotting errors."
);
create_exception!(
    figline,
    DataError,
    PlotError,
    "Invalid or mismatched plot input data."
);
create_exception!(
    figline,
    RenderError,
    PlotError,
    "Plot rendering or export failed."
);

#[derive(Debug)]
pub enum PlotLineError {
    Plot(String),
    Data(String),
    Render(String),
}

impl fmt::Display for PlotLineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plot(msg) | Self::Data(msg) | Self::Render(msg) => f.write_str(msg),
        }
    }
}

impl From<PlotLineError> for PyErr {
    fn from(err: PlotLineError) -> Self {
        match err {
            PlotLineError::Plot(msg) => PlotError::new_err(msg),
            PlotLineError::Data(msg) => DataError::new_err(msg),
            PlotLineError::Render(msg) => RenderError::new_err(msg),
        }
    }
}
