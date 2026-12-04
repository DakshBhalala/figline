use krilla::Document as KrillaDocument;
use krilla::color::rgb::Color as KrillaColor;
use krilla::geom::{PathBuilder, Point, Rect, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::surface::Surface;
use krilla::text::{GlyphId, KrillaGlyph};
use parley::PositionedLayoutItem;

use crate::data::Rgba;
use crate::error::PlotLineError;
use crate::figure::{AxesData, FigureInner, Series};
use crate::ticks::{FontEnv, PlotRect, PreparedAxes, prepare_figure, trace_line_points};

#[derive(Clone, Copy)]
enum TextHAlign {
    Left,
    Center,
    Right,
}

pub fn render_pdf(fig: &FigureInner) -> Result<Vec<u8>, PlotLineError> {
    let prepared = prepare_figure(fig)?;
    let scale = 72.0 / fig.dpi;
    let page_w = fig.width as f32 * scale;
    let page_h = fig.height as f32 * scale;

    let mut pdf = KrillaDocument::new();
    let settings = PageSettings::from_wh(page_w, page_h)
        .ok_or_else(|| PlotLineError::Render("invalid PDF page dimensions".into()))?;
    let mut page = pdf.start_page_with(settings);
    let mut surface = page.surface();
    surface.push_transform(&Transform::from_scale(scale, scale));

    fill_rect_krilla(
        &mut surface,
        PlotRect {
            x: 0.0,
            y: 0.0,
            w: fig.width as f32,
            h: fig.height as f32,
        },
        fig.bg,
    );

    FontEnv::with_shared(|env| {
        if let Some(title) = &fig.title {
            draw_text_krilla(
                &mut surface,
                env,
                title,
                fig.width as f32 * 0.5,
                22.0,
                15.0,
                true,
                Rgba::new(17, 24, 39, 255),
                TextHAlign::Center,
                false,
            )?;
        }

        for p_ax in &prepared.axes {
            let ax = &fig.axes[p_ax.row * fig.cols + p_ax.col];
            render_axes_pdf(&mut surface, env, ax, p_ax)?;
        }
        Ok(())
    })?;

    surface.pop();
    surface.finish();
    page.finish();

    pdf.finish()
        .map_err(|e| PlotLineError::Render(format!("PDF export failed: {e:?}")))
}

fn render_axes_pdf(
    surface: &mut Surface<'_>,
    env: &mut FontEnv,
    ax: &AxesData,
    p_ax: &PreparedAxes,
) -> Result<(), PlotLineError> {
    let plot = p_ax.plot;
    fill_rect_krilla(surface, plot, Rgba::new(255, 255, 255, 255));

    if ax.grid {
        let grid_color = Rgba::new(229, 231, 235, 255);
        for tick in &p_ax.xticks {
            let px = plot.x_to_px(tick.value, p_ax.xmin, p_ax.xmax);
            stroke_segment_krilla(surface, px, plot.y, px, plot.y + plot.h, grid_color, 1.0);
        }
        for tick in &p_ax.yticks {
            let py = plot.y_to_px(tick.value, p_ax.ymin, p_ax.ymax);
            stroke_segment_krilla(surface, plot.x, py, plot.x + plot.w, py, grid_color, 1.0);
        }
    }

    if let Some(rect) = Rect::from_xywh(plot.x, plot.y, plot.w, plot.h) {
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        if let Some(clip) = pb.finish() {
            surface.push_clip_path(&clip, &FillRule::NonZero);
            for series in &ax.series {
                match series {
                    Series::Line {
                        x, y, color, width, ..
                    } => draw_line_pdf(surface, p_ax, x, y, *color, *width),
                    Series::Scatter {
                        x, y, color, size, ..
                    } => draw_scatter_pdf(surface, p_ax, x, y, *color, *size),
                    Series::Bar { heights, color, .. } => {
                        draw_bar_pdf(surface, p_ax, heights, *color)
                    }
                    Series::Hist {
                        edges,
                        counts,
                        color,
                        ..
                    } => draw_hist_pdf(surface, p_ax, edges, counts, *color),
                    Series::Heatmap { matrix, cmap, .. } => {
                        draw_heatmap_pdf(surface, p_ax, matrix, *cmap)?;
                    }
                }
            }
            surface.pop();
        }
    }

    let border = Rgba::new(55, 65, 81, 255);
    stroke_rect_krilla(surface, plot, border, 1.0);

    let label_color = Rgba::new(31, 41, 55, 255);
    for tick in &p_ax.xticks {
        let px = plot.x_to_px(tick.value, p_ax.xmin, p_ax.xmax);
        stroke_segment_krilla(
            surface,
            px,
            plot.y + plot.h,
            px,
            plot.y + plot.h + 4.0,
            border,
            1.0,
        );
        draw_text_krilla(
            surface,
            env,
            &tick.label,
            px,
            plot.y + plot.h + 15.0,
            9.5,
            false,
            label_color,
            TextHAlign::Center,
            false,
        )?;
    }
    for tick in &p_ax.yticks {
        let py = plot.y_to_px(tick.value, p_ax.ymin, p_ax.ymax);
        stroke_segment_krilla(surface, plot.x - 4.0, py, plot.x, py, border, 1.0);
        draw_text_krilla(
            surface,
            env,
            &tick.label,
            plot.x - 7.0,
            py + 3.0,
            9.5,
            false,
            label_color,
            TextHAlign::Right,
            false,
        )?;
    }

    if let Some(title) = &ax.title {
        draw_text_krilla(
            surface,
            env,
            title,
            plot.x + plot.w * 0.5,
            plot.y - 10.0,
            12.0,
            true,
            Rgba::new(17, 24, 39, 255),
            TextHAlign::Center,
            false,
        )?;
    }
    if let Some(xlabel) = &ax.xlabel {
        draw_text_krilla(
            surface,
            env,
            xlabel,
            plot.x + plot.w * 0.5,
            plot.y + plot.h + 33.0,
            10.5,
            false,
            label_color,
            TextHAlign::Center,
            false,
        )?;
    }
    if let Some(ylabel) = &ax.ylabel {
        draw_text_krilla(
            surface,
            env,
            ylabel,
            plot.x - 44.0,
            plot.y + plot.h * 0.5,
            10.5,
            false,
            label_color,
            TextHAlign::Center,
            true,
        )?;
    }

    if !p_ax.legend.is_empty() {
        draw_legend_pdf(surface, env, p_ax)?;
    }
    if let Some(cb) = &p_ax.colorbar {
        draw_colorbar_pdf(surface, env, cb)?;
    }
    Ok(())
}

fn draw_line_pdf(
    surface: &mut Surface<'_>,
    p_ax: &PreparedAxes,
    x: &crate::data::NumericArray,
    y: &crate::data::NumericArray,
    color: Rgba,
    width: f32,
) {
    let mut pb = PathBuilder::new();
    trace_line_points(x, y, p_ax, |is_move, px, py| {
        if is_move {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    });

    if let Some(path) = pb.finish() {
        surface.set_fill(None);
        surface.set_stroke(Some(Stroke {
            paint: KrillaColor::new(color.r, color.g, color.b).into(),
            width,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Bevel,
            opacity: NormalizedF32::new(color.alpha_f32()).unwrap_or(NormalizedF32::ONE),
            ..Default::default()
        }));
        surface.draw_path(&path);
    }
}

fn draw_scatter_pdf(
    surface: &mut Surface<'_>,
    p_ax: &PreparedAxes,
    x: &crate::data::NumericArray,
    y: &crate::data::NumericArray,
    color: Rgba,
    radius: f32,
) {
    let plot = p_ax.plot;
    let mut xs = Vec::with_capacity(x.len());
    x.for_each(|_, v| xs.push(v));

    let mut pb = PathBuilder::new();
    let k = radius * 0.552_284_8;
    y.for_each(|i, yv| {
        let xv = xs[i];
        if xv.is_finite() && yv.is_finite() {
            let cx = plot.x_to_px(xv, p_ax.xmin, p_ax.xmax);
            let cy = plot.y_to_px(yv, p_ax.ymin, p_ax.ymax);
            pb.move_to(cx + radius, cy);
            pb.cubic_to(cx + radius, cy + k, cx + k, cy + radius, cx, cy + radius);
            pb.cubic_to(cx - k, cy + radius, cx - radius, cy + k, cx - radius, cy);
            pb.cubic_to(cx - radius, cy - k, cx - k, cy - radius, cx, cy - radius);
            pb.cubic_to(cx + k, cy - radius, cx + radius, cy - k, cx + radius, cy);
            pb.close();
        }
    });

    if let Some(path) = pb.finish() {
        surface.set_stroke(None);
        surface.set_fill(Some(Fill {
            paint: KrillaColor::new(color.r, color.g, color.b).into(),
            opacity: NormalizedF32::new(color.alpha_f32()).unwrap_or(NormalizedF32::ONE),
            rule: FillRule::NonZero,
        }));
        surface.draw_path(&path);
    }
}

fn draw_bar_pdf(
    surface: &mut Surface<'_>,
    p_ax: &PreparedAxes,
    heights: &crate::data::NumericArray,
    color: Rgba,
) {
    let plot = p_ax.plot;
    let zero_y = plot.y_to_px(0.0, p_ax.ymin, p_ax.ymax);
    let px_per_unit = plot.w / (p_ax.xmax - p_ax.xmin) as f32;
    let bar_w = (px_per_unit * 0.72).max(1.0);

    heights.for_each(|i, h| {
        if !h.is_finite() {
            return;
        }
        let cx = plot.x_to_px(i as f64, p_ax.xmin, p_ax.xmax);
        let y_val = plot.y_to_px(h, p_ax.ymin, p_ax.ymax);
        let top = y_val.min(zero_y);
        let rect_h = (y_val - zero_y).abs().max(0.5);
        fill_rect_krilla(
            surface,
            PlotRect {
                x: cx - bar_w * 0.5,
                y: top,
                w: bar_w,
                h: rect_h,
            },
            color,
        );
    });
}

fn draw_hist_pdf(
    surface: &mut Surface<'_>,
    p_ax: &PreparedAxes,
    edges: &[f64],
    counts: &[f64],
    color: Rgba,
) {
    let plot = p_ax.plot;
    let zero_y = plot.y_to_px(0.0, p_ax.ymin, p_ax.ymax);

    for (i, &count) in counts.iter().enumerate() {
        if count <= 0.0 {
            continue;
        }
        let x0 = plot.x_to_px(edges[i], p_ax.xmin, p_ax.xmax);
        let x1 = plot.x_to_px(edges[i + 1], p_ax.xmin, p_ax.xmax);
        let top = plot.y_to_px(count, p_ax.ymin, p_ax.ymax);
        let w = (x1 - x0 - 0.5).max(1.0);
        let h = (zero_y - top).max(0.5);
        fill_rect_krilla(
            surface,
            PlotRect {
                x: x0,
                y: top,
                w,
                h,
            },
            color,
        );
    }
}

fn draw_heatmap_pdf(
    surface: &mut Surface<'_>,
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
        fill_rect_krilla(
            surface,
            PlotRect {
                x: plot.x + c as f32 * cell_w,
                y: plot.y + r as f32 * cell_h,
                w: cell_w + 0.2,
                h: cell_h + 0.2,
            },
            col,
        );
    });
    Ok(())
}

fn draw_colorbar_pdf(
    surface: &mut Surface<'_>,
    env: &mut FontEnv,
    cb: &crate::ticks::ColorbarInfo,
) -> Result<(), PlotLineError> {
    let steps = 48usize;
    let step_h = cb.rect.h / steps as f32;
    for i in 0..steps {
        let t = 1.0 - (i as f64 / (steps - 1) as f64);
        let col = cb.cmap.sample(t);
        fill_rect_krilla(
            surface,
            PlotRect {
                x: cb.rect.x,
                y: cb.rect.y + i as f32 * step_h,
                w: cb.rect.w,
                h: step_h + 0.5,
            },
            col,
        );
    }
    stroke_rect_krilla(surface, cb.rect, Rgba::new(55, 65, 81, 255), 1.0);

    for tick in &cb.ticks {
        let py = cb.rect.y_to_px(tick.value, cb.min_v, cb.max_v);
        draw_text_krilla(
            surface,
            env,
            &tick.label,
            cb.rect.x + cb.rect.w + 5.0,
            py + 3.0,
            8.5,
            false,
            Rgba::new(31, 41, 55, 255),
            TextHAlign::Left,
            false,
        )?;
    }
    Ok(())
}

fn draw_legend_pdf(
    surface: &mut Surface<'_>,
    env: &mut FontEnv,
    p_ax: &PreparedAxes,
) -> Result<(), PlotLineError> {
    let row_h = 15.0;
    let mut max_w = 40.0_f32;
    for entry in &p_ax.legend {
        let l = env.shape(&entry.label, 9.0, false);
        max_w = max_w.max(l.width() + 26.0);
    }
    let box_h = p_ax.legend.len() as f32 * row_h + 8.0;
    let box_rect = PlotRect {
        x: p_ax.plot.x + p_ax.plot.w - max_w - 8.0,
        y: p_ax.plot.y + 8.0,
        w: max_w,
        h: box_h,
    };
    fill_rect_krilla(surface, box_rect, Rgba::new(255, 255, 255, 230));
    stroke_rect_krilla(surface, box_rect, Rgba::new(209, 213, 219, 255), 1.0);

    for (i, entry) in p_ax.legend.iter().enumerate() {
        let cy = box_rect.y + 11.0 + i as f32 * row_h;
        stroke_segment_krilla(
            surface,
            box_rect.x + 6.0,
            cy,
            box_rect.x + 18.0,
            cy,
            entry.color,
            2.5,
        );
        draw_text_krilla(
            surface,
            env,
            &entry.label,
            box_rect.x + 22.0,
            cy + 3.0,
            9.0,
            false,
            Rgba::new(31, 41, 55, 255),
            TextHAlign::Left,
            false,
        )?;
    }
    Ok(())
}

fn fill_rect_krilla(surface: &mut Surface<'_>, r: PlotRect, color: Rgba) {
    let Some(rect) = Rect::from_xywh(r.x, r.y, r.w, r.h) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    let Some(path) = pb.finish() else {
        return;
    };
    surface.set_stroke(None);
    surface.set_fill(Some(Fill {
        paint: KrillaColor::new(color.r, color.g, color.b).into(),
        opacity: NormalizedF32::new(color.alpha_f32()).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }));
    surface.draw_path(&path);
}

fn stroke_rect_krilla(surface: &mut Surface<'_>, r: PlotRect, color: Rgba, width: f32) {
    let Some(rect) = Rect::from_xywh(r.x, r.y, r.w, r.h) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    let Some(path) = pb.finish() else {
        return;
    };
    surface.set_fill(None);
    surface.set_stroke(Some(Stroke {
        paint: KrillaColor::new(color.r, color.g, color.b).into(),
        width,
        opacity: NormalizedF32::new(color.alpha_f32()).unwrap_or(NormalizedF32::ONE),
        ..Default::default()
    }));
    surface.draw_path(&path);
}

fn stroke_segment_krilla(
    surface: &mut Surface<'_>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: Rgba,
    width: f32,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    let Some(path) = pb.finish() else {
        return;
    };
    surface.set_fill(None);
    surface.set_stroke(Some(Stroke {
        paint: KrillaColor::new(color.r, color.g, color.b).into(),
        width,
        opacity: NormalizedF32::new(color.alpha_f32()).unwrap_or(NormalizedF32::ONE),
        ..Default::default()
    }));
    surface.draw_path(&path);
}

#[allow(clippy::too_many_arguments)]
fn draw_text_krilla(
    surface: &mut Surface<'_>,
    env: &mut FontEnv,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    bold: bool,
    color: Rgba,
    h_align: TextHAlign,
    rotated_90: bool,
) -> Result<(), PlotLineError> {
    if text.is_empty() {
        return Ok(());
    }
    let layout = env.shape(text, size, bold);
    let total_w = layout.width();
    let dx = match h_align {
        TextHAlign::Left => 0.0,
        TextHAlign::Center => -total_w * 0.5,
        TextHAlign::Right => -total_w,
    };

    if rotated_90 {
        surface.push_transform(&Transform::from_rotate_at(-90.0, x, y));
    }

    surface.set_stroke(None);
    surface.set_fill(Some(Fill {
        paint: KrillaColor::new(color.r, color.g, color.b).into(),
        opacity: NormalizedF32::new(color.alpha_f32()).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }));

    let mut glyphs_buf = Vec::new();
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                continue;
            };
            let run = glyph_run.run();
            let font_size = run.font_size();
            if font_size <= 0.0 {
                continue;
            }
            let parley_font = run.font();
            let krilla_font = env.krilla_font(&parley_font.data, parley_font.index)?;

            glyphs_buf.clear();
            let fallback_range = run.text_range();
            for cluster in run.visual_clusters() {
                let cluster_range = cluster.text_range();
                for g in cluster.glyphs() {
                    glyphs_buf.push(KrillaGlyph::new(
                        GlyphId::new(g.id),
                        g.advance / font_size,
                        g.x / font_size,
                        -g.y / font_size,
                        0.0,
                        cluster_range.clone(),
                        None,
                    ));
                }
            }
            if glyphs_buf.is_empty() {
                for g in glyph_run.glyphs() {
                    glyphs_buf.push(KrillaGlyph::new(
                        GlyphId::new(g.id),
                        g.advance / font_size,
                        g.x / font_size,
                        -g.y / font_size,
                        0.0,
                        fallback_range.clone(),
                        None,
                    ));
                }
            }

            let start = Point::from_xy(x + dx + glyph_run.offset(), y);
            surface.draw_glyphs(start, &glyphs_buf, krilla_font, text, font_size, false);
        }
    }

    if rotated_90 {
        surface.pop();
    }
    Ok(())
}
