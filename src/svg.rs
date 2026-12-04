use std::fmt::Write as _;

use crate::data::Rgba;
use crate::error::PlotLineError;
use crate::figure::{AxesData, FigureInner, Series};
use crate::ticks::{PreparedAxes, prepare_figure, trace_line_points};

pub fn render_svg(fig: &FigureInner) -> Result<String, PlotLineError> {
    let prepared = prepare_figure(fig)?;
    let mut out = String::with_capacity(4096);
    let bg = fig.bg.to_hex();

    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
        fig.width, fig.height, fig.width, fig.height
    );
    let _ = writeln!(
        out,
        "<rect width=\"{}\" height=\"{}\" fill=\"{bg}\" />",
        fig.width, fig.height
    );

    if let Some(title) = &fig.title {
        let _ = writeln!(
            out,
            "<text x=\"{:.2}\" y=\"24\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"15\" font-weight=\"bold\" fill=\"#111827\">{}</text>",
            fig.width as f32 * 0.5,
            xml_escape(title)
        );
    }

    for (idx, p_ax) in prepared.axes.iter().enumerate() {
        let ax = &fig.axes[p_ax.row * fig.cols + p_ax.col];
        render_axes_svg(&mut out, idx, ax, p_ax)?;
    }

    out.push_str("</svg>\n");
    Ok(out)
}

fn render_axes_svg(
    out: &mut String,
    idx: usize,
    ax: &AxesData,
    p_ax: &PreparedAxes,
) -> Result<(), PlotLineError> {
    let plot = p_ax.plot;
    let clip_id = format!("plot-clip-{idx}");

    let _ = writeln!(
        out,
        "<defs><clipPath id=\"{clip_id}\"><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" /></clipPath></defs>",
        plot.x, plot.y, plot.w, plot.h
    );
    let _ = writeln!(
        out,
        "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"#ffffff\" />",
        plot.x, plot.y, plot.w, plot.h
    );

    if ax.grid {
        for tick in &p_ax.xticks {
            let px = plot.x_to_px(tick.value, p_ax.xmin, p_ax.xmax);
            let _ = writeln!(
                out,
                "<line x1=\"{px:.2}\" y1=\"{:.2}\" x2=\"{px:.2}\" y2=\"{:.2}\" stroke=\"#e5e7eb\" stroke-width=\"1\" />",
                plot.y,
                plot.y + plot.h
            );
        }
        for tick in &p_ax.yticks {
            let py = plot.y_to_px(tick.value, p_ax.ymin, p_ax.ymax);
            let _ = writeln!(
                out,
                "<line x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\" stroke=\"#e5e7eb\" stroke-width=\"1\" />",
                plot.x,
                plot.x + plot.w
            );
        }
    }

    let _ = writeln!(out, "<g clip-path=\"url(#{clip_id})\">");
    for series in &ax.series {
        match series {
            Series::Line {
                x, y, color, width, ..
            } => write_svg_line(out, p_ax, x, y, *color, *width),
            Series::Scatter {
                x, y, color, size, ..
            } => write_svg_scatter(out, p_ax, x, y, *color, *size),
            Series::Bar { heights, color, .. } => write_svg_bars(out, p_ax, heights, *color),
            Series::Hist {
                edges,
                counts,
                color,
                ..
            } => write_svg_hist(out, p_ax, edges, counts, *color),
            Series::Heatmap { matrix, cmap, .. } => write_svg_heatmap(out, p_ax, matrix, *cmap)?,
        }
    }
    out.push_str("</g>\n");

    let _ = writeln!(
        out,
        "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"none\" stroke=\"#374151\" stroke-width=\"1\" />",
        plot.x, plot.y, plot.w, plot.h
    );

    for tick in &p_ax.xticks {
        let px = plot.x_to_px(tick.value, p_ax.xmin, p_ax.xmax);
        let _ = writeln!(
            out,
            "<line x1=\"{px:.2}\" y1=\"{:.2}\" x2=\"{px:.2}\" y2=\"{:.2}\" stroke=\"#374151\" stroke-width=\"1\" />",
            plot.y + plot.h,
            plot.y + plot.h + 4.0
        );
        let _ = writeln!(
            out,
            "<text x=\"{px:.2}\" y=\"{:.2}\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"9.5\" fill=\"#1f2937\">{}</text>",
            plot.y + plot.h + 15.0,
            xml_escape(&tick.label)
        );
    }

    for tick in &p_ax.yticks {
        let py = plot.y_to_px(tick.value, p_ax.ymin, p_ax.ymax);
        let _ = writeln!(
            out,
            "<line x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\" stroke=\"#374151\" stroke-width=\"1\" />",
            plot.x - 4.0,
            plot.x
        );
        let _ = writeln!(
            out,
            "<text x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\" font-family=\"sans-serif\" font-size=\"9.5\" fill=\"#1f2937\">{}</text>",
            plot.x - 7.0,
            py + 3.0,
            xml_escape(&tick.label)
        );
    }

    if let Some(title) = &ax.title {
        let _ = writeln!(
            out,
            "<text x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"12\" font-weight=\"bold\" fill=\"#111827\">{}</text>",
            plot.x + plot.w * 0.5,
            plot.y - 10.0,
            xml_escape(title)
        );
    }
    if let Some(xlabel) = &ax.xlabel {
        let _ = writeln!(
            out,
            "<text x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"10.5\" fill=\"#1f2937\">{}</text>",
            plot.x + plot.w * 0.5,
            plot.y + plot.h + 33.0,
            xml_escape(xlabel)
        );
    }
    if let Some(ylabel) = &ax.ylabel {
        let lx = plot.x - 44.0;
        let ly = plot.y + plot.h * 0.5;
        let _ = writeln!(
            out,
            "<text x=\"{lx:.2}\" y=\"{ly:.2}\" text-anchor=\"middle\" transform=\"rotate(-90 {lx:.2} {ly:.2})\" font-family=\"sans-serif\" font-size=\"10.5\" fill=\"#1f2937\">{}</text>",
            xml_escape(ylabel)
        );
    }

    if !p_ax.legend.is_empty() {
        let row_h = 15.0;
        let box_w = p_ax
            .legend
            .iter()
            .map(|e| e.label.len() as f32 * 5.8 + 30.0)
            .fold(52.0_f32, f32::max);
        let box_h = p_ax.legend.len() as f32 * row_h + 8.0;
        let bx = plot.x + plot.w - box_w - 8.0;
        let by = plot.y + 8.0;
        let _ = writeln!(
            out,
            "<rect x=\"{bx:.2}\" y=\"{by:.2}\" width=\"{box_w:.2}\" height=\"{box_h:.2}\" fill=\"#ffffff\" fill-opacity=\"0.9\" stroke=\"#d1d5db\" stroke-width=\"1\" />"
        );
        for (i, entry) in p_ax.legend.iter().enumerate() {
            let cy = by + 11.0 + i as f32 * row_h;
            let _ = writeln!(
                out,
                "<line x1=\"{:.2}\" y1=\"{cy:.2}\" x2=\"{:.2}\" y2=\"{cy:.2}\" stroke=\"{}\" stroke-width=\"2.5\" />",
                bx + 6.0,
                bx + 18.0,
                entry.color.to_hex()
            );
            let _ = writeln!(
                out,
                "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"sans-serif\" font-size=\"9\" fill=\"#1f2937\">{}</text>",
                bx + 22.0,
                cy + 3.0,
                xml_escape(&entry.label)
            );
        }
    }

    if let Some(cb) = &p_ax.colorbar {
        let steps = 48usize;
        let step_h = cb.rect.h / steps as f32;
        for i in 0..steps {
            let t = 1.0 - (i as f64 / (steps - 1) as f64);
            let col = cb.cmap.sample(t);
            let _ = writeln!(
                out,
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\" />",
                cb.rect.x,
                cb.rect.y + i as f32 * step_h,
                cb.rect.w,
                step_h + 0.5,
                col.to_hex()
            );
        }
        let _ = writeln!(
            out,
            "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"none\" stroke=\"#374151\" stroke-width=\"1\" />",
            cb.rect.x, cb.rect.y, cb.rect.w, cb.rect.h
        );
        for tick in &cb.ticks {
            let py = cb.rect.y_to_px(tick.value, cb.min_v, cb.max_v);
            let _ = writeln!(
                out,
                "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"sans-serif\" font-size=\"8.5\" fill=\"#1f2937\">{}</text>",
                cb.rect.x + cb.rect.w + 5.0,
                py + 3.0,
                xml_escape(&tick.label)
            );
        }
    }

    Ok(())
}

fn write_svg_line(
    out: &mut String,
    p_ax: &PreparedAxes,
    x: &crate::data::NumericArray,
    y: &crate::data::NumericArray,
    color: Rgba,
    width: f32,
) {
    let mut path = String::with_capacity(4096);
    trace_line_points(x, y, p_ax, |is_move, px, py| {
        let cmd = if is_move { 'M' } else { 'L' };
        let _ = write!(path, "{cmd}{px:.2},{py:.2}");
    });

    if !path.is_empty() {
        let _ = writeln!(
            out,
            "<path d=\"{path}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linecap=\"butt\" stroke-linejoin=\"bevel\" />",
            color.to_hex()
        );
    }
}

fn write_svg_scatter(
    out: &mut String,
    p_ax: &PreparedAxes,
    x: &crate::data::NumericArray,
    y: &crate::data::NumericArray,
    color: Rgba,
    size: f32,
) {
    let plot = p_ax.plot;
    let mut xs = Vec::with_capacity(x.len());
    x.for_each(|_, v| xs.push(v));

    let _ = writeln!(
        out,
        "<g fill=\"{}\" fill-opacity=\"{:.3}\">",
        color.to_hex(),
        color.alpha_f32()
    );
    y.for_each(|i, yv| {
        let xv = xs[i];
        if xv.is_finite() && yv.is_finite() {
            let px = plot.x_to_px(xv, p_ax.xmin, p_ax.xmax);
            let py = plot.y_to_px(yv, p_ax.ymin, p_ax.ymax);
            let _ = writeln!(
                out,
                "<circle cx=\"{px:.2}\" cy=\"{py:.2}\" r=\"{size:.2}\" />"
            );
        }
    });
    out.push_str("</g>\n");
}

fn write_svg_bars(
    out: &mut String,
    p_ax: &PreparedAxes,
    heights: &crate::data::NumericArray,
    color: Rgba,
) {
    let plot = p_ax.plot;
    let zero_y = plot.y_to_px(0.0, p_ax.ymin, p_ax.ymax);
    let px_per_unit = plot.w / (p_ax.xmax - p_ax.xmin) as f32;
    let bar_w = (px_per_unit * 0.72).max(1.0);
    let hex = color.to_hex();

    heights.for_each(|i, h| {
        if !h.is_finite() {
            return;
        }
        let cx = plot.x_to_px(i as f64, p_ax.xmin, p_ax.xmax);
        let y_val = plot.y_to_px(h, p_ax.ymin, p_ax.ymax);
        let top = y_val.min(zero_y);
        let rect_h = (y_val - zero_y).abs().max(0.5);
        let _ = writeln!(
            out,
            "<rect x=\"{:.2}\" y=\"{top:.2}\" width=\"{bar_w:.2}\" height=\"{rect_h:.2}\" fill=\"{hex}\" />",
            cx - bar_w * 0.5
        );
    });
}

fn write_svg_hist(
    out: &mut String,
    p_ax: &PreparedAxes,
    edges: &[f64],
    counts: &[f64],
    color: Rgba,
) {
    let plot = p_ax.plot;
    let zero_y = plot.y_to_px(0.0, p_ax.ymin, p_ax.ymax);
    let hex = color.to_hex();

    for (i, &count) in counts.iter().enumerate() {
        if count <= 0.0 {
            continue;
        }
        let x0 = plot.x_to_px(edges[i], p_ax.xmin, p_ax.xmax);
        let x1 = plot.x_to_px(edges[i + 1], p_ax.xmin, p_ax.xmax);
        let top = plot.y_to_px(count, p_ax.ymin, p_ax.ymax);
        let w = (x1 - x0 - 0.5).max(1.0);
        let h = (zero_y - top).max(0.5);
        let _ = writeln!(
            out,
            "<rect x=\"{x0:.2}\" y=\"{top:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" fill=\"{hex}\" />"
        );
    }
}

fn write_svg_heatmap(
    out: &mut String,
    p_ax: &PreparedAxes,
    matrix: &crate::data::Matrix2D,
    cmap: crate::data::Colormap,
) -> Result<(), PlotLineError> {
    let plot = p_ax.plot;
    let (vmin, vmax) = matrix.min_max()?;
    let span = (vmax - vmin).abs().max(f64::EPSILON);
    let cell_w = plot.w / matrix.cols as f32;
    let cell_h = plot.h / matrix.rows as f32;

    matrix.for_each_row_major(|r, c, val| {
        if !val.is_finite() {
            return;
        }
        let col = cmap.sample((val - vmin) / span);
        let x = plot.x + c as f32 * cell_w;
        let y = plot.y + r as f32 * cell_h;
        let _ = writeln!(
            out,
            "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\" />",
            cell_w + 0.2,
            cell_h + 0.2,
            col.to_hex()
        );
    });
    Ok(())
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}
