use parley::PositionedLayoutItem;
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, PremultipliedColorU8,
    Rect, Stroke, Transform,
};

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

struct TinySkiaPen<'a> {
    pb: &'a mut PathBuilder,
    ox: f32,
    oy: f32,
}

impl OutlinePen for TinySkiaPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(self.ox + x, self.oy - y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(self.ox + x, self.oy - y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.pb
            .quad_to(self.ox + cx0, self.oy - cy0, self.ox + x, self.oy - y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.pb.cubic_to(
            self.ox + cx0,
            self.oy - cy0,
            self.ox + cx1,
            self.oy - cy1,
            self.ox + x,
            self.oy - y,
        );
    }

    fn close(&mut self) {
        self.pb.close();
    }
}

pub fn render_png(fig: &FigureInner) -> Result<Vec<u8>, PlotLineError> {
    let prepared = prepare_figure(fig)?;
    let mut pixmap = Pixmap::new(fig.width, fig.height)
        .ok_or_else(|| PlotLineError::Render("failed to allocate PNG pixmap".into()))?;
    pixmap.fill(Color::from_rgba8(fig.bg.r, fig.bg.g, fig.bg.b, fig.bg.a));

    FontEnv::with_shared(|env| {
        if let Some(title) = &fig.title {
            draw_text(
                &mut pixmap,
                env,
                title,
                fig.width as f32 * 0.5,
                22.0,
                15.0,
                true,
                Rgba::new(17, 24, 39, 255),
                TextHAlign::Center,
                false,
            );
        }

        for p_ax in &prepared.axes {
            let ax = &fig.axes[p_ax.row * fig.cols + p_ax.col];
            render_axes_raster(&mut pixmap, env, ax, p_ax, fig.width, fig.height)?;
        }
        Ok(())
    })?;

    pixmap
        .encode_png()
        .map_err(|e| PlotLineError::Render(format!("PNG encoding failed: {e}")))
}

fn render_axes_raster(
    pixmap: &mut Pixmap,
    env: &mut FontEnv,
    ax: &AxesData,
    p_ax: &PreparedAxes,
    fig_w: u32,
    fig_h: u32,
) -> Result<(), PlotLineError> {
    let plot = p_ax.plot;

    // White plot interior.
    fill_rect_rgba(pixmap, plot, Rgba::new(255, 255, 255, 255), false);

    // Major gridlines.
    if ax.grid {
        let grid_color = Rgba::new(229, 231, 235, 255);
        for tick in &p_ax.xticks {
            let px = plot.x_to_px(tick.value, p_ax.xmin, p_ax.xmax);
            stroke_segment(pixmap, px, plot.y, px, plot.y + plot.h, grid_color, 1.0);
        }
        for tick in &p_ax.yticks {
            let py = plot.y_to_px(tick.value, p_ax.ymin, p_ax.ymax);
            stroke_segment(pixmap, plot.x, py, plot.x + plot.w, py, grid_color, 1.0);
        }
    }

    let mut mask = Mask::new(fig_w, fig_h)
        .ok_or_else(|| PlotLineError::Render("failed to allocate clip mask".into()))?;
    if let Some(rect) = Rect::from_xywh(plot.x, plot.y, plot.w, plot.h) {
        let clip_path = PathBuilder::from_rect(rect);
        mask.fill_path(&clip_path, FillRule::Winding, false, Transform::identity());
    }

    for series in &ax.series {
        match series {
            Series::Line {
                x, y, color, width, ..
            } => draw_line_series(pixmap, &mask, p_ax, x, y, *color, *width),
            Series::Scatter {
                x, y, color, size, ..
            } => draw_scatter_series(pixmap, p_ax, x, y, *color, *size),
            Series::Bar { heights, color, .. } => {
                draw_bar_series(pixmap, &mask, p_ax, heights, *color)
            }
            Series::Hist {
                edges,
                counts,
                color,
                ..
            } => draw_hist_series(pixmap, &mask, p_ax, edges, counts, *color),
            Series::Heatmap { matrix, cmap, .. } => {
                draw_heatmap_series(pixmap, &mask, p_ax, matrix, *cmap)?;
            }
        }
    }

    // Plot border and tick marks.
    let border = Rgba::new(55, 65, 81, 255);
    stroke_rect(pixmap, plot, border, 1.0);

    let tick_color = Rgba::new(55, 65, 81, 255);
    let label_color = Rgba::new(31, 41, 55, 255);
    for tick in &p_ax.xticks {
        let px = plot.x_to_px(tick.value, p_ax.xmin, p_ax.xmax);
        stroke_segment(
            pixmap,
            px,
            plot.y + plot.h,
            px,
            plot.y + plot.h + 4.0,
            tick_color,
            1.0,
        );
        draw_text(
            pixmap,
            env,
            &tick.label,
            px,
            plot.y + plot.h + 15.0,
            9.5,
            false,
            label_color,
            TextHAlign::Center,
            false,
        );
    }

    for tick in &p_ax.yticks {
        let py = plot.y_to_px(tick.value, p_ax.ymin, p_ax.ymax);
        stroke_segment(pixmap, plot.x - 4.0, py, plot.x, py, tick_color, 1.0);
        draw_text(
            pixmap,
            env,
            &tick.label,
            plot.x - 7.0,
            py + 3.0,
            9.5,
            false,
            label_color,
            TextHAlign::Right,
            false,
        );
    }

    if let Some(title) = &ax.title {
        draw_text(
            pixmap,
            env,
            title,
            plot.x + plot.w * 0.5,
            plot.y - 10.0,
            12.0,
            true,
            Rgba::new(17, 24, 39, 255),
            TextHAlign::Center,
            false,
        );
    }
    if let Some(xlabel) = &ax.xlabel {
        draw_text(
            pixmap,
            env,
            xlabel,
            plot.x + plot.w * 0.5,
            plot.y + plot.h + 33.0,
            10.5,
            false,
            label_color,
            TextHAlign::Center,
            false,
        );
    }
    if let Some(ylabel) = &ax.ylabel {
        draw_text(
            pixmap,
            env,
            ylabel,
            plot.x - 44.0,
            plot.y + plot.h * 0.5,
            10.5,
            false,
            label_color,
            TextHAlign::Center,
            true,
        );
    }

    if !p_ax.legend.is_empty() {
        draw_legend_raster(pixmap, env, p_ax);
    }

    if let Some(cb) = &p_ax.colorbar {
        draw_colorbar_raster(pixmap, env, cb);
    }

    let _ = &p_ax.categorical_x;
    Ok(())
}

fn draw_line_series(
    pixmap: &mut Pixmap,
    mask: &Mask,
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
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Bevel,
            ..Default::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), Some(mask));
    }
}

fn draw_scatter_series(
    pixmap: &mut Pixmap,
    p_ax: &PreparedAxes,
    x: &crate::data::NumericArray,
    y: &crate::data::NumericArray,
    color: Rgba,
    radius: f32,
) {
    let plot = p_ax.plot;
    let r = radius.max(0.75);
    let pad = (r.ceil() as i32) + 1;
    let mut stamp: Vec<(i32, i32, u8)> = Vec::new();
    for dy in -pad..=pad {
        for dx in -pad..=pad {
            let dist = ((dx * dx + dy * dy) as f32).sqrt();
            let cov = (r + 0.5 - dist).clamp(0.0, 1.0);
            let sa = (cov * color.a as f32).round() as u8;
            if sa > 0 {
                stamp.push((dx, dy, sa));
            }
        }
    }

    let min_x = plot.x.floor().max(0.0) as i32;
    let max_x = (plot.x + plot.w).ceil().min(pixmap.width() as f32) as i32;
    let min_y = plot.y.floor().max(0.0) as i32;
    let max_y = (plot.y + plot.h).ceil().min(pixmap.height() as f32) as i32;
    let stride = pixmap.width() as i32;
    let pixels = pixmap.pixels_mut();
    let opaque = PremultipliedColorU8::from_rgba(color.r, color.g, color.b, 255).unwrap();

    let mut plot_point = |xv: f64, yv: f64| {
        if !xv.is_finite() || !yv.is_finite() {
            return;
        }
        let cx = plot.x_to_px(xv, p_ax.xmin, p_ax.xmax).round() as i32;
        let cy = plot.y_to_px(yv, p_ax.ymin, p_ax.ymax).round() as i32;
        if cx + pad < min_x || cx - pad >= max_x || cy + pad < min_y || cy - pad >= max_y {
            return;
        }

        if cx - pad >= min_x && cx + pad < max_x && cy - pad >= min_y && cy + pad < max_y {
            for &(dx, dy, src_a) in &stamp {
                let dst = &mut pixels[((cy + dy) * stride + (cx + dx)) as usize];
                *dst = if src_a == 255 {
                    opaque
                } else {
                    blend_over(*dst, color.r, color.g, color.b, src_a)
                };
            }
            return;
        }

        for &(dx, dy, src_a) in &stamp {
            let px = cx + dx;
            let py = cy + dy;
            if px < min_x || px >= max_x || py < min_y || py >= max_y {
                continue;
            }
            let dst = &mut pixels[(py * stride + px) as usize];
            *dst = if src_a == 255 {
                opaque
            } else {
                blend_over(*dst, color.r, color.g, color.b, src_a)
            };
        }
    };

    if let (Some(xs), Some(ys)) = (x.as_f64_slice(), y.as_f64_slice()) {
        for (&xv, &yv) in xs.iter().zip(ys.iter()) {
            plot_point(xv, yv);
        }
    } else {
        for i in 0..x.len() {
            plot_point(x.get(i), y.get(i));
        }
    }
}

#[inline]
fn blend_over(dst: PremultipliedColorU8, sr: u8, sg: u8, sb: u8, sa: u8) -> PremultipliedColorU8 {
    let a = sa as u32;
    let inv = 255 - a;
    let r = ((sr as u32 * a + dst.red() as u32 * inv + 127) / 255).min(255) as u8;
    let g = ((sg as u32 * a + dst.green() as u32 * inv + 127) / 255).min(255) as u8;
    let b = ((sb as u32 * a + dst.blue() as u32 * inv + 127) / 255).min(255) as u8;
    let out_a = (a + (dst.alpha() as u32 * inv + 127) / 255).min(255) as u8;
    PremultipliedColorU8::from_rgba(r, g, b, out_a).unwrap_or(dst)
}

fn draw_bar_series(
    pixmap: &mut Pixmap,
    mask: &Mask,
    p_ax: &PreparedAxes,
    heights: &crate::data::NumericArray,
    color: Rgba,
) {
    let plot = p_ax.plot;
    let zero_y = plot.y_to_px(0.0, p_ax.ymin, p_ax.ymax);
    let px_per_unit = plot.w / (p_ax.xmax - p_ax.xmin) as f32;
    let bar_w = (px_per_unit * 0.72).max(1.0);

    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    paint.anti_alias = false;

    heights.for_each(|i, h| {
        if !h.is_finite() {
            return;
        }
        let cx = plot.x_to_px(i as f64, p_ax.xmin, p_ax.xmax);
        let y_val = plot.y_to_px(h, p_ax.ymin, p_ax.ymax);
        let top = y_val.min(zero_y);
        let rect_h = (y_val - zero_y).abs().max(0.5);
        if let Some(rect) = Rect::from_xywh(cx - bar_w * 0.5, top, bar_w, rect_h) {
            pixmap.fill_rect(rect, &paint, Transform::identity(), Some(mask));
        }
    });
}

fn draw_hist_series(
    pixmap: &mut Pixmap,
    mask: &Mask,
    p_ax: &PreparedAxes,
    edges: &[f64],
    counts: &[f64],
    color: Rgba,
) {
    let plot = p_ax.plot;
    let zero_y = plot.y_to_px(0.0, p_ax.ymin, p_ax.ymax);

    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    paint.anti_alias = false;

    for (i, &count) in counts.iter().enumerate() {
        if count <= 0.0 {
            continue;
        }
        let x0 = plot.x_to_px(edges[i], p_ax.xmin, p_ax.xmax);
        let x1 = plot.x_to_px(edges[i + 1], p_ax.xmin, p_ax.xmax);
        let top = plot.y_to_px(count, p_ax.ymin, p_ax.ymax);
        let w = (x1 - x0 - 0.5).max(1.0);
        let h = (zero_y - top).max(0.5);
        if let Some(rect) = Rect::from_xywh(x0, top, w, h) {
            pixmap.fill_rect(rect, &paint, Transform::identity(), Some(mask));
        }
    }
}

fn draw_heatmap_series(
    pixmap: &mut Pixmap,
    mask: &Mask,
    p_ax: &PreparedAxes,
    matrix: &crate::data::Matrix2D,
    cmap: crate::data::Colormap,
) -> Result<(), PlotLineError> {
    let plot = p_ax.plot;
    let (vmin, vmax) = matrix.min_max()?;
    let span = (vmax - vmin).abs().max(f64::EPSILON);
    let cell_w = plot.w / matrix.cols as f32;
    let cell_h = plot.h / matrix.rows as f32;

    let mut paint = Paint {
        anti_alias: false,
        ..Default::default()
    };

    matrix.for_each_row_major(|r, c, val| {
        if !val.is_finite() {
            return;
        }
        let t = (val - vmin) / span;
        let col = cmap.sample(t);
        paint.set_color_rgba8(col.r, col.g, col.b, col.a);
        let x = plot.x + c as f32 * cell_w;
        let y = plot.y + r as f32 * cell_h;
        if let Some(rect) = Rect::from_xywh(x, y, cell_w + 0.3, cell_h + 0.3) {
            pixmap.fill_rect(rect, &paint, Transform::identity(), Some(mask));
        }
    });
    Ok(())
}

fn draw_colorbar_raster(pixmap: &mut Pixmap, env: &mut FontEnv, cb: &crate::ticks::ColorbarInfo) {
    let steps = (cb.rect.h.ceil() as usize).clamp(32, 256);
    let step_h = cb.rect.h / steps as f32;
    let mut paint = Paint {
        anti_alias: false,
        ..Default::default()
    };
    for i in 0..steps {
        let t = 1.0 - (i as f64 / (steps - 1).max(1) as f64);
        let col = cb.cmap.sample(t);
        paint.set_color_rgba8(col.r, col.g, col.b, col.a);
        if let Some(rect) = Rect::from_xywh(
            cb.rect.x,
            cb.rect.y + i as f32 * step_h,
            cb.rect.w,
            step_h + 0.5,
        ) {
            pixmap.fill_rect(rect, &paint, Transform::identity(), None);
        }
    }
    stroke_rect(pixmap, cb.rect, Rgba::new(55, 65, 81, 255), 1.0);

    for tick in &cb.ticks {
        let py = cb.rect.y_to_px(tick.value, cb.min_v, cb.max_v);
        stroke_segment(
            pixmap,
            cb.rect.x + cb.rect.w,
            py,
            cb.rect.x + cb.rect.w + 3.0,
            py,
            Rgba::new(55, 65, 81, 255),
            1.0,
        );
        draw_text(
            pixmap,
            env,
            &tick.label,
            cb.rect.x + cb.rect.w + 5.0,
            py + 3.0,
            8.5,
            false,
            Rgba::new(31, 41, 55, 255),
            TextHAlign::Left,
            false,
        );
    }
}

fn draw_legend_raster(pixmap: &mut Pixmap, env: &mut FontEnv, p_ax: &PreparedAxes) {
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
    fill_rect_rgba(pixmap, box_rect, Rgba::new(255, 255, 255, 225), true);
    stroke_rect(pixmap, box_rect, Rgba::new(209, 213, 219, 255), 1.0);

    for (i, entry) in p_ax.legend.iter().enumerate() {
        let cy = box_rect.y + 11.0 + i as f32 * row_h;
        stroke_segment(
            pixmap,
            box_rect.x + 6.0,
            cy,
            box_rect.x + 18.0,
            cy,
            entry.color,
            2.5,
        );
        draw_text(
            pixmap,
            env,
            &entry.label,
            box_rect.x + 22.0,
            cy + 3.0,
            9.0,
            false,
            Rgba::new(31, 41, 55, 255),
            TextHAlign::Left,
            false,
        );
    }
}

fn fill_rect_rgba(pixmap: &mut Pixmap, r: PlotRect, color: Rgba, aa: bool) {
    let Some(rect) = Rect::from_xywh(r.x, r.y, r.w, r.h) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    paint.anti_alias = aa;
    pixmap.fill_rect(rect, &paint, Transform::identity(), None);
}

fn stroke_rect(pixmap: &mut Pixmap, r: PlotRect, color: Rgba, width: f32) {
    let Some(rect) = Rect::from_xywh(r.x, r.y, r.w, r.h) else {
        return;
    };
    let path = PathBuilder::from_rect(rect);
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    paint.anti_alias = false;
    let stroke = Stroke {
        width,
        ..Default::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn stroke_segment(
    pixmap: &mut Pixmap,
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
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    paint.anti_alias = false;
    let stroke = Stroke {
        width,
        ..Default::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    pixmap: &mut Pixmap,
    env: &mut FontEnv,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    bold: bool,
    color: Rgba,
    h_align: TextHAlign,
    rotated_90: bool,
) {
    if text.is_empty() {
        return;
    }
    let layout = env.shape(text, size, bold);
    let total_w = layout.width();
    let dx = match h_align {
        TextHAlign::Left => 0.0,
        TextHAlign::Center => -total_w * 0.5,
        TextHAlign::Right => -total_w,
    };

    let mut pb = PathBuilder::new();
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                continue;
            };
            let run = glyph_run.run();
            let font = run.font();
            let font_size = run.font_size();
            let Ok(font_ref) = FontRef::from_index(font.data.as_ref(), font.index) else {
                continue;
            };
            let outlines = font_ref.outline_glyphs();
            let coords: Vec<NormalizedCoord> = run
                .normalized_coords()
                .iter()
                .map(|&c| NormalizedCoord::from_bits(c.to_bits()))
                .collect();

            let mut run_x = x + dx + glyph_run.offset();
            let run_y = y;
            for g in glyph_run.glyphs() {
                let gx = run_x + g.x;
                let gy = run_y + g.y;
                run_x += g.advance;
                if let Some(outline) = outlines.get(GlyphId::from(g.id)) {
                    let mut pen = TinySkiaPen {
                        pb: &mut pb,
                        ox: gx,
                        oy: gy,
                    };
                    let settings =
                        DrawSettings::unhinted(Size::new(font_size), LocationRef::new(&coords));
                    let _ = outline.draw(settings, &mut pen);
                }
            }
        }
    }

    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        let transform = if rotated_90 {
            Transform::from_rotate_at(-90.0, x, y)
        } else {
            Transform::identity()
        };
        pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
    }
}
