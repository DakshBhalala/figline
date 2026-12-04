use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use krilla::Data as KrillaData;
use krilla::text::Font as KrillaFont;
use parley::fontique::Blob;
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, GenericFamily, Layout,
    LayoutContext, LineHeight, StyleProperty,
};

use crate::data::{NumericArray, Rgba};
use crate::error::PlotLineError;
use crate::figure::{AxesData, FigureInner, Series};

pub const PALETTE: [Rgba; 8] = [
    Rgba::new(31, 119, 180, 255),
    Rgba::new(255, 127, 14, 255),
    Rgba::new(44, 160, 44, 255),
    Rgba::new(214, 39, 40, 255),
    Rgba::new(148, 103, 189, 255),
    Rgba::new(140, 86, 75, 255),
    Rgba::new(227, 119, 194, 255),
    Rgba::new(127, 127, 127, 255),
];

pub struct FontEnv {
    pub font_cx: FontContext,
    pub layout_cx: LayoutContext<()>,
    krilla_cache: HashMap<(u64, u32), KrillaFont>,
}

static SHARED_FONT_ENV: OnceLock<Mutex<FontEnv>> = OnceLock::new();

impl FontEnv {
    pub fn with_shared<T>(
        f: impl FnOnce(&mut FontEnv) -> Result<T, PlotLineError>,
    ) -> Result<T, PlotLineError> {
        let lock = SHARED_FONT_ENV.get_or_init(|| {
            let mut font_cx = FontContext::new();
            font_cx.source_cache.make_shared();
            Mutex::new(FontEnv {
                font_cx,
                layout_cx: LayoutContext::new(),
                krilla_cache: HashMap::new(),
            })
        });
        let mut guard = lock.lock().expect("shared font env poisoned");
        f(&mut guard)
    }

    pub fn shape(&mut self, text: &str, size: f32, bold: bool) -> Layout<()> {
        let mut builder = self
            .layout_cx
            .ranged_builder(&mut self.font_cx, text, 1.0, false);
        builder.push_default(FontFamily::from(GenericFamily::SansSerif));
        builder.push_default(StyleProperty::FontSize(size));
        builder.push_default(StyleProperty::FontWeight(if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        }));
        builder.push_default(LineHeight::FontSizeRelative(1.2));
        let mut layout = builder.build(text);
        layout.set_alignment(Alignment::Left, AlignmentOptions::default());
        layout.break_all_lines(None);
        layout
    }

    pub fn krilla_font(
        &mut self,
        data: &Blob<u8>,
        index: u32,
    ) -> Result<KrillaFont, PlotLineError> {
        let key = (data.id(), index);
        if let Some(font) = self.krilla_cache.get(&key) {
            return Ok(font.clone());
        }
        let font = KrillaFont::new(KrillaData::from(data.as_ref().to_vec()), index)
            .ok_or_else(|| PlotLineError::Render("failed to load font into krilla".into()))?;
        self.krilla_cache.insert(key, font.clone());
        Ok(font)
    }
}

#[derive(Clone, Copy)]
pub struct PlotRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PlotRect {
    pub fn x_to_px(&self, val: f64, xmin: f64, xmax: f64) -> f32 {
        let t = (val - xmin) / (xmax - xmin);
        self.x + (t as f32) * self.w
    }

    pub fn y_to_px(&self, val: f64, ymin: f64, ymax: f64) -> f32 {
        let t = (val - ymin) / (ymax - ymin);
        self.y + self.h - (t as f32) * self.h
    }
}

pub struct Tick {
    pub value: f64,
    pub label: String,
}

pub struct LegendEntry {
    pub label: String,
    pub color: Rgba,
}

pub struct ColorbarInfo {
    pub rect: PlotRect,
    pub cmap: crate::data::Colormap,
    pub min_v: f64,
    pub max_v: f64,
    pub ticks: Vec<Tick>,
}

pub struct PreparedAxes {
    pub row: usize,
    pub col: usize,
    pub plot: PlotRect,
    pub xmin: f64,
    pub xmax: f64,
    pub ymin: f64,
    pub ymax: f64,
    pub xticks: Vec<Tick>,
    pub yticks: Vec<Tick>,
    pub categorical_x: bool,
    pub legend: Vec<LegendEntry>,
    pub colorbar: Option<ColorbarInfo>,
}

pub struct PreparedFigure {
    pub axes: Vec<PreparedAxes>,
}

pub fn prepare_figure(fig: &FigureInner) -> Result<PreparedFigure, PlotLineError> {
    let w = fig.width as f32;
    let h = fig.height as f32;
    let top_pad = if fig.title.is_some() { 42.0 } else { 14.0 };
    let left_outer = 14.0;
    let right_outer = 18.0;
    let bottom_outer = 14.0;

    let cell_w = (w - left_outer - right_outer) / (fig.cols as f32);
    let cell_h = (h - top_pad - bottom_outer) / (fig.rows as f32);

    let mut prepared = Vec::with_capacity(fig.axes.len());
    for (idx, ax) in fig.axes.iter().enumerate() {
        let row = idx / fig.cols;
        let col = idx % fig.cols;
        let cx = left_outer + col as f32 * cell_w;
        let cy = top_pad + row as f32 * cell_h;

        let has_colorbar = ax
            .series
            .iter()
            .any(|s| matches!(s, Series::Heatmap { colorbar: true, .. }));
        let m_left = if ax.ylabel.is_some() { 62.0 } else { 48.0 };
        let m_right = if has_colorbar { 62.0 } else { 16.0 };
        let m_top = if ax.title.is_some() { 28.0 } else { 12.0 };
        let m_bottom = if ax.xlabel.is_some() { 44.0 } else { 28.0 };

        let plot_w = (cell_w - m_left - m_right).max(20.0);
        let plot_h = (cell_h - m_top - m_bottom).max(20.0);
        let plot = PlotRect {
            x: cx + m_left,
            y: cy + m_top,
            w: plot_w,
            h: plot_h,
        };

        prepared.push(prepare_axes(ax, row, col, plot)?);
    }

    Ok(PreparedFigure { axes: prepared })
}

fn prepare_axes(
    ax: &AxesData,
    row: usize,
    col: usize,
    plot: PlotRect,
) -> Result<PreparedAxes, PlotLineError> {
    let (mut xmin, mut xmax, mut ymin, mut ymax, cat_labels, hm_info) = compute_bounds(ax)?;

    if let Some((lx0, lx1)) = ax.xlim {
        xmin = lx0;
        xmax = lx1;
    }
    if let Some((ly0, ly1)) = ax.ylim {
        ymin = ly0;
        ymax = ly1;
    }
    if (xmax - xmin).abs() < f64::EPSILON {
        xmin -= 0.5;
        xmax += 0.5;
    }
    if (ymax - ymin).abs() < f64::EPSILON {
        ymin -= 0.5;
        ymax += 0.5;
    }

    let (xticks, categorical_x) = if let Some(labels) = cat_labels {
        let step = (labels.len() / 10).max(1);
        let ticks = labels
            .iter()
            .enumerate()
            .filter(|(i, _)| i % step == 0)
            .map(|(i, lbl)| Tick {
                value: i as f64,
                label: lbl.clone(),
            })
            .collect();
        (ticks, true)
    } else {
        let count = ((plot.w / 85.0).round() as usize).clamp(3, 9);
        (nice_ticks(xmin, xmax, count), false)
    };

    let y_count = ((plot.h / 55.0).round() as usize).clamp(3, 8);
    let yticks = nice_ticks(ymin, ymax, y_count);

    let legend = if ax.legend {
        ax.series.iter().filter_map(|s| s.legend_entry()).collect()
    } else {
        Vec::new()
    };

    let colorbar = hm_info.map(|(cmap, min_v, max_v)| {
        let cb_rect = PlotRect {
            x: plot.x + plot.w + 10.0,
            y: plot.y,
            w: 14.0,
            h: plot.h,
        };
        let ticks = nice_ticks(min_v, max_v, 5);
        ColorbarInfo {
            rect: cb_rect,
            cmap,
            min_v,
            max_v,
            ticks,
        }
    });

    Ok(PreparedAxes {
        row,
        col,
        plot,
        xmin,
        xmax,
        ymin,
        ymax,
        xticks,
        yticks,
        categorical_x,
        legend,
        colorbar,
    })
}

#[allow(clippy::type_complexity)]
fn compute_bounds(
    ax: &AxesData,
) -> Result<
    (
        f64,
        f64,
        f64,
        f64,
        Option<Vec<String>>,
        Option<(crate::data::Colormap, f64, f64)>,
    ),
    PlotLineError,
> {
    if ax.series.is_empty() {
        return Ok((0.0, 1.0, 0.0, 1.0, None, None));
    }

    let mut xmin = f64::INFINITY;
    let mut xmax = f64::NEG_INFINITY;
    let mut ymin = f64::INFINITY;
    let mut ymax = f64::NEG_INFINITY;
    let mut has_xy = false;
    let mut has_bar_or_hist = false;
    let mut cat_labels: Option<Vec<String>> = None;
    let mut hm_info: Option<(crate::data::Colormap, f64, f64)> = None;

    for series in &ax.series {
        match series {
            Series::Line { x, y, .. } | Series::Scatter { x, y, .. } => {
                if let Some((x0, x1)) = x.min_max()
                    && let Some((y0, y1)) = y.min_max()
                {
                    has_xy = true;
                    xmin = xmin.min(x0);
                    xmax = xmax.max(x1);
                    ymin = ymin.min(y0);
                    ymax = ymax.max(y1);
                }
            }
            Series::Bar {
                labels, heights, ..
            } => {
                has_bar_or_hist = true;
                xmin = xmin.min(-0.5);
                xmax = xmax.max(labels.len() as f64 - 0.5);
                if let Some((h0, h1)) = heights.min_max() {
                    ymin = ymin.min(h0.min(0.0));
                    ymax = ymax.max(h1.max(0.0));
                }
                if cat_labels.is_none() {
                    cat_labels = Some(labels.clone());
                }
            }
            Series::Hist { edges, counts, .. } => {
                has_bar_or_hist = true;
                xmin = xmin.min(edges[0]);
                xmax = xmax.max(*edges.last().unwrap_or(&1.0));
                let max_c = counts.iter().copied().fold(0.0_f64, f64::max);
                ymin = ymin.min(0.0);
                ymax = ymax.max(max_c);
            }
            Series::Heatmap {
                matrix,
                cmap,
                colorbar,
            } => {
                xmin = xmin.min(0.0);
                xmax = xmax.max(matrix.cols as f64);
                ymin = ymin.min(0.0);
                ymax = ymax.max(matrix.rows as f64);
                let (vmin, vmax) = matrix.min_max()?;
                if *colorbar {
                    hm_info = Some((*cmap, vmin, vmax));
                }
            }
        }
    }

    if !xmin.is_finite() || !ymin.is_finite() {
        return Err(PlotLineError::Data(
            "plot data contains no finite values".into(),
        ));
    }

    if has_xy && !has_bar_or_hist {
        let y_pad = (ymax - ymin) * 0.05;
        ymin -= y_pad;
        ymax += y_pad;
    } else if has_bar_or_hist {
        let y_pad = (ymax - ymin) * 0.08;
        if ymin < 0.0 {
            ymin -= y_pad;
        }
        ymax += y_pad;
    }

    Ok((xmin, xmax, ymin, ymax, cat_labels, hm_info))
}

fn nice_ticks(min: f64, max: f64, target_count: usize) -> Vec<Tick> {
    let range = nice_num(max - min, false);
    let step = nice_num(
        range / ((target_count.saturating_sub(1)).max(1) as f64),
        true,
    );
    if !step.is_finite() || step <= 0.0 {
        return vec![Tick {
            value: min,
            label: format_tick(min, 1.0),
        }];
    }

    let start = (min / step).ceil() * step;
    let end = (max / step).floor() * step;
    let mut ticks = Vec::new();
    let mut v = start;
    let eps = step * 1e-6;
    while v <= end + eps && ticks.len() < 32 {
        let clean = if v.abs() < eps { 0.0 } else { v };
        ticks.push(Tick {
            value: clean,
            label: format_tick(clean, step),
        });
        v += step;
    }
    if ticks.is_empty() {
        ticks.push(Tick {
            value: min,
            label: format_tick(min, step),
        });
    }
    ticks
}

fn nice_num(range: f64, round: bool) -> f64 {
    if range <= 0.0 || !range.is_finite() {
        return 1.0;
    }
    let exp = range.log10().floor();
    let frac = range / 10.0_f64.powf(exp);
    let nice = if round {
        if frac < 1.5 {
            1.0
        } else if frac < 3.0 {
            2.0
        } else if frac < 7.0 {
            5.0
        } else {
            10.0
        }
    } else if frac <= 1.0 {
        1.0
    } else if frac <= 2.0 {
        2.0
    } else if frac <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * 10.0_f64.powf(exp)
}

pub fn format_tick(val: f64, step: f64) -> String {
    if val == 0.0 {
        return "0".into();
    }
    let abs = val.abs();
    if abs >= 1e5 || (abs > 0.0 && abs < 1e-3) {
        return format!("{val:.2e}");
    }
    let decimals = if step >= 1.0 {
        0
    } else {
        ((-step.log10()).ceil() as usize).min(6)
    };
    let s = format!("{val:.decimals$}");
    if decimals > 0 && s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    }
}

/// Emits screen-space `(is_move, px, py)` segments into `emit`, applying lossless
/// per-pixel-column min/max decimation for dense monotonic x series.
pub fn trace_line_points(
    x: &NumericArray,
    y: &NumericArray,
    p_ax: &PreparedAxes,
    mut emit: impl FnMut(bool, f32, f32),
) {
    let n = x.len();
    let plot = p_ax.plot;
    let bucket_count = (plot.w.ceil() as usize).max(1) * 2;

    if n > bucket_count * 2
        && let (Some(xs), Some(ys)) = (x.as_f64_slice(), y.as_f64_slice())
        && is_monotonic_non_decreasing(xs)
    {
        trace_decimated(xs, ys, p_ax, bucket_count, &mut emit);
        return;
    }

    let mut pen_down = false;
    if let (Some(xs), Some(ys)) = (x.as_f64_slice(), y.as_f64_slice()) {
        for (&xv, &yv) in xs.iter().zip(ys.iter()) {
            if xv.is_finite() && yv.is_finite() {
                let px = plot.x_to_px(xv, p_ax.xmin, p_ax.xmax);
                let py = plot.y_to_px(yv, p_ax.ymin, p_ax.ymax);
                emit(!pen_down, px, py);
                pen_down = true;
            } else {
                pen_down = false;
            }
        }
        return;
    }

    for i in 0..n {
        let xv = x.get(i);
        let yv = y.get(i);
        if xv.is_finite() && yv.is_finite() {
            let px = plot.x_to_px(xv, p_ax.xmin, p_ax.xmax);
            let py = plot.y_to_px(yv, p_ax.ymin, p_ax.ymax);
            emit(!pen_down, px, py);
            pen_down = true;
        } else {
            pen_down = false;
        }
    }
}

fn is_monotonic_non_decreasing(xs: &[f64]) -> bool {
    let mut prev = f64::NEG_INFINITY;
    for &v in xs {
        if !v.is_finite() || v < prev {
            return false;
        }
        prev = v;
    }
    true
}

fn trace_decimated(
    xs: &[f64],
    ys: &[f64],
    p_ax: &PreparedAxes,
    buckets: usize,
    emit_seg: &mut impl FnMut(bool, f32, f32),
) {
    let plot = p_ax.plot;
    let x_span = p_ax.xmax - p_ax.xmin;
    let scale_x = buckets as f64 / x_span;

    let mut cur_bucket: Option<isize> = None;
    let mut first_px = 0.0_f32;
    let mut first_py = 0.0_f32;
    let mut min_py = f32::INFINITY;
    let mut max_py = f32::NEG_INFINITY;
    let mut min_px = 0.0_f32;
    let mut max_px = 0.0_f32;
    let mut last_px = 0.0_f32;
    let mut last_py = 0.0_f32;
    let mut pen_down = false;

    let flush = |pen_down: &mut bool,
                 first_px: f32,
                 first_py: f32,
                 min_px: f32,
                 min_py: f32,
                 max_px: f32,
                 max_py: f32,
                 last_px: f32,
                 last_py: f32,
                 emit_seg: &mut dyn FnMut(bool, f32, f32)| {
        let mut step = |px: f32, py: f32| {
            emit_seg(!*pen_down, px, py);
            *pen_down = true;
        };
        step(first_px, first_py);
        if (min_py - first_py).abs() > 0.1 {
            step(min_px, min_py);
        }
        if (max_py - min_py).abs() > 0.1 {
            step(max_px, max_py);
        }
        if (last_py - max_py).abs() > 0.1 || (last_px - max_px).abs() > 0.1 {
            step(last_px, last_py);
        }
    };

    for (&xv, &yv) in xs.iter().zip(ys.iter()) {
        if !yv.is_finite() {
            if cur_bucket.take().is_some() {
                flush(
                    &mut pen_down,
                    first_px,
                    first_py,
                    min_px,
                    min_py,
                    max_px,
                    max_py,
                    last_px,
                    last_py,
                    emit_seg,
                );
            }
            pen_down = false;
            continue;
        }

        let b = ((xv - p_ax.xmin) * scale_x).floor() as isize;
        let px = plot.x_to_px(xv, p_ax.xmin, p_ax.xmax);
        let py = plot.y_to_px(yv, p_ax.ymin, p_ax.ymax);

        if cur_bucket == Some(b) {
            if py < min_py {
                min_py = py;
                min_px = px;
            }
            if py > max_py {
                max_py = py;
                max_px = px;
            }
            last_px = px;
            last_py = py;
        } else {
            if cur_bucket.is_some() {
                flush(
                    &mut pen_down,
                    first_px,
                    first_py,
                    min_px,
                    min_py,
                    max_px,
                    max_py,
                    last_px,
                    last_py,
                    emit_seg,
                );
            }
            cur_bucket = Some(b);
            first_px = px;
            first_py = py;
            min_px = px;
            min_py = py;
            max_px = px;
            max_py = py;
            last_px = px;
            last_py = py;
        }
    }

    if cur_bucket.is_some() {
        flush(
            &mut pen_down,
            first_px,
            first_py,
            min_px,
            min_py,
            max_px,
            max_py,
            last_px,
            last_py,
            emit_seg,
        );
    }
}
