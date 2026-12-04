use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pyo3::prelude::*;
use pyo3::types::PyBytes;

use crate::data::{
    Colormap, Matrix2D, NumericArray, Rgba, compute_histogram, parse_color, parse_hex_color,
};
use crate::error::PlotLineError;
use crate::ticks::{LegendEntry, PALETTE};
use crate::{pdf, raster, svg};

pub enum Series {
    Line {
        x: NumericArray,
        y: NumericArray,
        label: Option<String>,
        color: Rgba,
        width: f32,
    },
    Scatter {
        x: NumericArray,
        y: NumericArray,
        label: Option<String>,
        color: Rgba,
        size: f32,
    },
    Bar {
        labels: Vec<String>,
        heights: NumericArray,
        label: Option<String>,
        color: Rgba,
    },
    Hist {
        edges: Vec<f64>,
        counts: Vec<f64>,
        label: Option<String>,
        color: Rgba,
    },
    Heatmap {
        matrix: Matrix2D,
        cmap: Colormap,
        colorbar: bool,
    },
}

impl Series {
    pub fn legend_entry(&self) -> Option<LegendEntry> {
        match self {
            Self::Line { label, color, .. }
            | Self::Scatter { label, color, .. }
            | Self::Bar { label, color, .. }
            | Self::Hist { label, color, .. } => label.as_ref().map(|l| LegendEntry {
                label: l.clone(),
                color: *color,
            }),
            Self::Heatmap { .. } => None,
        }
    }
}

pub struct AxesData {
    pub title: Option<String>,
    pub xlabel: Option<String>,
    pub ylabel: Option<String>,
    pub xlim: Option<(f64, f64)>,
    pub ylim: Option<(f64, f64)>,
    pub grid: bool,
    pub legend: bool,
    pub series: Vec<Series>,
    color_idx: usize,
}

impl AxesData {
    fn new() -> Self {
        Self {
            title: None,
            xlabel: None,
            ylabel: None,
            xlim: None,
            ylim: None,
            grid: true,
            legend: false,
            series: Vec::new(),
            color_idx: 0,
        }
    }

    fn next_color(&mut self) -> Rgba {
        let c = PALETTE[self.color_idx % PALETTE.len()];
        self.color_idx += 1;
        c
    }
}

pub struct FigureInner {
    pub width: u32,
    pub height: u32,
    pub dpi: f32,
    pub rows: usize,
    pub cols: usize,
    pub title: Option<String>,
    pub bg: Rgba,
    pub axes: Vec<AxesData>,
}

/// Subplot axes handle bound to a `(row, col)` cell in a `Figure`.
#[pyclass]
pub struct Axes {
    inner: Arc<Mutex<FigureInner>>,
    idx: usize,
}

impl Axes {
    fn add_line(
        &self,
        py: Python<'_>,
        x: &Bound<'_, PyAny>,
        y: &Bound<'_, PyAny>,
        label: Option<String>,
        color: Option<&Bound<'_, PyAny>>,
        width: f32,
    ) -> PyResult<()> {
        if !width.is_finite() || width <= 0.0 {
            return Err(PlotLineError::Plot("line width must be > 0".into()).into());
        }
        let x_arr = NumericArray::from_py(py, x)?;
        let y_arr = NumericArray::from_py(py, y)?;
        if x_arr.is_empty() || x_arr.len() != y_arr.len() {
            return Err(PlotLineError::Data(format!(
                "x and y must be non-empty and equal length (got {} and {})",
                x_arr.len(),
                y_arr.len()
            ))
            .into());
        }

        let mut guard = self.inner.lock().expect("figure lock poisoned");
        let ax = &mut guard.axes[self.idx];
        let rgba = match color {
            Some(c) if !c.is_none() => parse_color(Some(c), PALETTE[0])?,
            _ => ax.next_color(),
        };
        ax.series.push(Series::Line {
            x: x_arr,
            y: y_arr,
            label,
            color: rgba,
            width,
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn add_scatter(
        &self,
        py: Python<'_>,
        x: &Bound<'_, PyAny>,
        y: &Bound<'_, PyAny>,
        label: Option<String>,
        color: Option<&Bound<'_, PyAny>>,
        size: f32,
        alpha: f32,
    ) -> PyResult<()> {
        if !size.is_finite() || size <= 0.0 {
            return Err(PlotLineError::Plot("scatter size must be > 0".into()).into());
        }
        if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
            return Err(PlotLineError::Plot("alpha must be in [0.0, 1.0]".into()).into());
        }
        let x_arr = NumericArray::from_py(py, x)?;
        let y_arr = NumericArray::from_py(py, y)?;
        if x_arr.is_empty() || x_arr.len() != y_arr.len() {
            return Err(PlotLineError::Data(format!(
                "x and y must be non-empty and equal length (got {} and {})",
                x_arr.len(),
                y_arr.len()
            ))
            .into());
        }

        let mut guard = self.inner.lock().expect("figure lock poisoned");
        let ax = &mut guard.axes[self.idx];
        let base_rgba = match color {
            Some(c) if !c.is_none() => parse_color(Some(c), PALETTE[0])?,
            _ => ax.next_color(),
        };
        ax.series.push(Series::Scatter {
            x: x_arr,
            y: y_arr,
            label,
            color: base_rgba.with_alpha(alpha),
            size,
        });
        Ok(())
    }

    fn add_bar(
        &self,
        py: Python<'_>,
        labels: Vec<String>,
        heights: &Bound<'_, PyAny>,
        label: Option<String>,
        color: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let h_arr = NumericArray::from_py(py, heights)?;
        if labels.is_empty() || labels.len() != h_arr.len() {
            return Err(PlotLineError::Data(format!(
                "labels and heights must be non-empty and equal length (got {} and {})",
                labels.len(),
                h_arr.len()
            ))
            .into());
        }

        let mut guard = self.inner.lock().expect("figure lock poisoned");
        let ax = &mut guard.axes[self.idx];
        let rgba = match color {
            Some(c) if !c.is_none() => parse_color(Some(c), PALETTE[0])?,
            _ => ax.next_color(),
        };
        ax.series.push(Series::Bar {
            labels,
            heights: h_arr,
            label,
            color: rgba,
        });
        Ok(())
    }

    fn add_hist(
        &self,
        py: Python<'_>,
        values: &Bound<'_, PyAny>,
        bins: usize,
        label: Option<String>,
        color: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let arr = NumericArray::from_py(py, values)?;
        if arr.is_empty() {
            return Err(PlotLineError::Data("histogram values cannot be empty".into()).into());
        }
        let (edges, counts) = py
            .detach(|| compute_histogram(&arr, bins))
            .map_err(PyErr::from)?;

        let mut guard = self.inner.lock().expect("figure lock poisoned");
        let ax = &mut guard.axes[self.idx];
        let rgba = match color {
            Some(c) if !c.is_none() => parse_color(Some(c), PALETTE[0])?,
            _ => ax.next_color(),
        };
        ax.series.push(Series::Hist {
            edges,
            counts,
            label,
            color: rgba,
        });
        Ok(())
    }

    fn add_heatmap(
        &self,
        py: Python<'_>,
        matrix: &Bound<'_, PyAny>,
        cmap: &str,
        colorbar: bool,
    ) -> PyResult<()> {
        let mat = Matrix2D::from_py(py, matrix)?;
        let cmap = Colormap::parse(cmap)?;
        let mut guard = self.inner.lock().expect("figure lock poisoned");
        guard.axes[self.idx].series.push(Series::Heatmap {
            matrix: mat,
            cmap,
            colorbar,
        });
        Ok(())
    }
}

#[pymethods]
impl Axes {
    /// Plots a 2D line series.
    #[pyo3(signature = (x, y, label=None, color=None, width=1.5))]
    fn line(
        &self,
        py: Python<'_>,
        x: Bound<'_, PyAny>,
        y: Bound<'_, PyAny>,
        label: Option<String>,
        color: Option<Bound<'_, PyAny>>,
        width: f32,
    ) -> PyResult<()> {
        self.add_line(py, &x, &y, label, color.as_ref(), width)
    }

    /// Plots a 2D scatter series.
    #[pyo3(signature = (x, y, label=None, color=None, size=3.5, alpha=1.0))]
    #[allow(clippy::too_many_arguments)]
    fn scatter(
        &self,
        py: Python<'_>,
        x: Bound<'_, PyAny>,
        y: Bound<'_, PyAny>,
        label: Option<String>,
        color: Option<Bound<'_, PyAny>>,
        size: f32,
        alpha: f32,
    ) -> PyResult<()> {
        self.add_scatter(py, &x, &y, label, color.as_ref(), size, alpha)
    }

    /// Plots a vertical bar chart.
    #[pyo3(signature = (labels, heights, label=None, color=None))]
    fn bar(
        &self,
        py: Python<'_>,
        labels: Vec<String>,
        heights: Bound<'_, PyAny>,
        label: Option<String>,
        color: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.add_bar(py, labels, &heights, label, color.as_ref())
    }

    /// Bins `values` in Rust and plots a histogram.
    #[pyo3(signature = (values, bins=20, label=None, color=None))]
    fn hist(
        &self,
        py: Python<'_>,
        values: Bound<'_, PyAny>,
        bins: usize,
        label: Option<String>,
        color: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.add_hist(py, &values, bins, label, color.as_ref())
    }

    /// Plots a 2D matrix heatmap using a built-in colormap.
    #[pyo3(signature = (matrix, cmap="viridis", colorbar=true))]
    fn heatmap(
        &self,
        py: Python<'_>,
        matrix: Bound<'_, PyAny>,
        cmap: &str,
        colorbar: bool,
    ) -> PyResult<()> {
        self.add_heatmap(py, &matrix, cmap, colorbar)
    }

    /// Sets the subplot title.
    fn title(&self, text: String) {
        self.inner.lock().expect("figure lock poisoned").axes[self.idx].title = Some(text);
    }

    /// Sets the x-axis label.
    fn xlabel(&self, text: String) {
        self.inner.lock().expect("figure lock poisoned").axes[self.idx].xlabel = Some(text);
    }

    /// Sets the y-axis label.
    fn ylabel(&self, text: String) {
        self.inner.lock().expect("figure lock poisoned").axes[self.idx].ylabel = Some(text);
    }

    /// Sets explicit `(xmin, xmax)` limits.
    fn xlim(&self, min: f64, max: f64) -> PyResult<()> {
        if !min.is_finite() || !max.is_finite() || min >= max {
            return Err(PlotLineError::Data("xlim requires finite min < max".into()).into());
        }
        self.inner.lock().expect("figure lock poisoned").axes[self.idx].xlim = Some((min, max));
        Ok(())
    }

    /// Sets explicit `(ymin, ymax)` limits.
    fn ylim(&self, min: f64, max: f64) -> PyResult<()> {
        if !min.is_finite() || !max.is_finite() || min >= max {
            return Err(PlotLineError::Data("ylim requires finite min < max".into()).into());
        }
        self.inner.lock().expect("figure lock poisoned").axes[self.idx].ylim = Some((min, max));
        Ok(())
    }

    /// Enables or disables major gridlines.
    fn grid(&self, enabled: bool) {
        self.inner.lock().expect("figure lock poisoned").axes[self.idx].grid = enabled;
    }

    /// Enables or disables the subplot legend.
    fn legend(&self, enabled: bool) {
        self.inner.lock().expect("figure lock poisoned").axes[self.idx].legend = enabled;
    }
}

/// Top-level 2D figure container supporting PNG, SVG, and PDF export.
#[pyclass]
pub struct Figure {
    inner: Arc<Mutex<FigureInner>>,
}

impl Figure {
    fn single_axes(&self) -> Result<Axes, PlotLineError> {
        let guard = self.inner.lock().expect("figure lock poisoned");
        if guard.rows != 1 || guard.cols != 1 {
            return Err(PlotLineError::Plot(
                "use fig.axes(row, col) when rows > 1 or cols > 1".into(),
            ));
        }
        Ok(Axes {
            inner: self.inner.clone(),
            idx: 0,
        })
    }
}

#[pymethods]
impl Figure {
    #[new]
    #[pyo3(signature = (
        width=800,
        height=500,
        dpi=100.0,
        rows=1,
        cols=1,
        title=None,
        bg="#ffffff",
    ))]
    fn new(
        width: u32,
        height: u32,
        dpi: f32,
        rows: usize,
        cols: usize,
        title: Option<String>,
        bg: &str,
    ) -> PyResult<Self> {
        if width == 0 || height == 0 {
            return Err(PlotLineError::Plot("width and height must be > 0".into()).into());
        }
        if !dpi.is_finite() || dpi <= 0.0 {
            return Err(PlotLineError::Plot("dpi must be > 0".into()).into());
        }
        if rows == 0 || cols == 0 {
            return Err(PlotLineError::Plot("rows and cols must be >= 1".into()).into());
        }
        let bg = parse_hex_color(bg)?;
        let total = rows * cols;
        let axes = (0..total).map(|_| AxesData::new()).collect();
        Ok(Self {
            inner: Arc::new(Mutex::new(FigureInner {
                width,
                height,
                dpi,
                rows,
                cols,
                title,
                bg,
                axes,
            })),
        })
    }

    /// Returns the `Axes` handle at `(row, col)`.
    #[pyo3(signature = (row=0, col=0))]
    fn axes(&self, row: usize, col: usize) -> PyResult<Axes> {
        let guard = self.inner.lock().expect("figure lock poisoned");
        if row >= guard.rows || col >= guard.cols {
            return Err(PlotLineError::Plot(format!(
                "axes ({row}, {col}) out of bounds for {}x{} grid",
                guard.rows, guard.cols
            ))
            .into());
        }
        Ok(Axes {
            inner: self.inner.clone(),
            idx: row * guard.cols + col,
        })
    }

    /// Convenience pass-through to `axes(0, 0).line(...)` for single-axes figures.
    #[pyo3(signature = (x, y, label=None, color=None, width=1.5))]
    fn line(
        &self,
        py: Python<'_>,
        x: Bound<'_, PyAny>,
        y: Bound<'_, PyAny>,
        label: Option<String>,
        color: Option<Bound<'_, PyAny>>,
        width: f32,
    ) -> PyResult<()> {
        self.single_axes()?
            .add_line(py, &x, &y, label, color.as_ref(), width)
    }

    /// Convenience pass-through to `axes(0, 0).scatter(...)` for single-axes figures.
    #[pyo3(signature = (x, y, label=None, color=None, size=3.5, alpha=1.0))]
    #[allow(clippy::too_many_arguments)]
    fn scatter(
        &self,
        py: Python<'_>,
        x: Bound<'_, PyAny>,
        y: Bound<'_, PyAny>,
        label: Option<String>,
        color: Option<Bound<'_, PyAny>>,
        size: f32,
        alpha: f32,
    ) -> PyResult<()> {
        self.single_axes()?
            .add_scatter(py, &x, &y, label, color.as_ref(), size, alpha)
    }

    /// Convenience pass-through to `axes(0, 0).bar(...)` for single-axes figures.
    #[pyo3(signature = (labels, heights, label=None, color=None))]
    fn bar(
        &self,
        py: Python<'_>,
        labels: Vec<String>,
        heights: Bound<'_, PyAny>,
        label: Option<String>,
        color: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.single_axes()?
            .add_bar(py, labels, &heights, label, color.as_ref())
    }

    /// Convenience pass-through to `axes(0, 0).hist(...)` for single-axes figures.
    #[pyo3(signature = (values, bins=20, label=None, color=None))]
    fn hist(
        &self,
        py: Python<'_>,
        values: Bound<'_, PyAny>,
        bins: usize,
        label: Option<String>,
        color: Option<Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.single_axes()?
            .add_hist(py, &values, bins, label, color.as_ref())
    }

    /// Convenience pass-through to `axes(0, 0).heatmap(...)` for single-axes figures.
    #[pyo3(signature = (matrix, cmap="viridis", colorbar=true))]
    fn heatmap(
        &self,
        py: Python<'_>,
        matrix: Bound<'_, PyAny>,
        cmap: &str,
        colorbar: bool,
    ) -> PyResult<()> {
        self.single_axes()?.add_heatmap(py, &matrix, cmap, colorbar)
    }

    /// Sets the single-axes title, or figure title if multi-subplot.
    fn title(&self, text: String) {
        let mut guard = self.inner.lock().expect("figure lock poisoned");
        if guard.rows == 1 && guard.cols == 1 && guard.title.is_none() {
            guard.axes[0].title = Some(text);
        } else {
            guard.title = Some(text);
        }
    }

    fn xlabel(&self, text: String) -> PyResult<()> {
        self.single_axes()?.xlabel(text);
        Ok(())
    }

    fn ylabel(&self, text: String) -> PyResult<()> {
        self.single_axes()?.ylabel(text);
        Ok(())
    }

    fn xlim(&self, min: f64, max: f64) -> PyResult<()> {
        self.single_axes()?.xlim(min, max)
    }

    fn ylim(&self, min: f64, max: f64) -> PyResult<()> {
        self.single_axes()?.ylim(min, max)
    }

    fn grid(&self, enabled: bool) -> PyResult<()> {
        self.single_axes()?.grid(enabled);
        Ok(())
    }

    fn legend(&self, enabled: bool) -> PyResult<()> {
        self.single_axes()?.legend(enabled);
        Ok(())
    }

    /// Rasterizes the figure to PNG bytes with the GIL released.
    fn to_png<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
        let inner = self.inner.clone();
        let bytes = py
            .detach(|| {
                let guard = inner.lock().expect("figure lock poisoned");
                raster::render_png(&guard)
            })
            .map_err(PyErr::from)?;
        Ok(PyBytes::new(py, &bytes))
    }

    /// Renders the figure to an SVG string with the GIL released.
    fn to_svg(&self, py: Python<'_>) -> PyResult<String> {
        let inner = self.inner.clone();
        py.detach(|| {
            let guard = inner.lock().expect("figure lock poisoned");
            svg::render_svg(&guard)
        })
        .map_err(PyErr::from)
    }

    /// Renders the figure to vector PDF bytes with the GIL released.
    fn to_pdf<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
        let inner = self.inner.clone();
        let bytes = py
            .detach(|| {
                let guard = inner.lock().expect("figure lock poisoned");
                pdf::render_pdf(&guard)
            })
            .map_err(PyErr::from)?;
        Ok(PyBytes::new(py, &bytes))
    }

    /// Renders and saves the figure, dispatching by `.png`, `.svg`, or `.pdf` extension.
    fn save(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let inner = self.inner.clone();
        py.detach(|| -> Result<(), PlotLineError> {
            let guard = inner.lock().expect("figure lock poisoned");
            let bytes = match ext.as_str() {
                "png" => raster::render_png(&guard)?,
                "svg" => svg::render_svg(&guard)?.into_bytes(),
                "pdf" => pdf::render_pdf(&guard)?,
                _ => {
                    return Err(PlotLineError::Render(format!(
                        "unsupported file extension '.{ext}'; expected .png, .svg, or .pdf"
                    )));
                }
            };
            std::fs::write(&path, bytes).map_err(|e| {
                PlotLineError::Render(format!("failed to write {}: {e}", path.display()))
            })
        })
        .map_err(PyErr::from)
    }
}
