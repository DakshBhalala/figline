import io
import struct
import xml.etree.ElementTree as ET
from pathlib import Path

import numpy as np
import pytest
from figline import DataError, Figure, PlotError, RenderError
from pypdf import PdfReader


def _png_dimensions(data: bytes) -> tuple[int, int]:
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    assert data[12:16] == b"IHDR"
    w, h = struct.unpack("!II", data[16:24])
    return int(w), int(h)


def test_exception_hierarchy() -> None:
    assert issubclass(DataError, PlotError)
    assert issubclass(RenderError, PlotError)


def test_single_axes_line_and_exports(tmp_path: Path) -> None:
    x = np.linspace(0.0, 10.0, 200, dtype=np.float64)
    y = np.sin(x)

    fig = Figure(width=800, height=500, dpi=100)
    fig.line(x, y, label="sin(x)", color="#2563eb", width=2.0)
    fig.scatter(x[::10], y[::10], label="samples", color=(220, 38, 38), size=4.0, alpha=0.8)
    fig.title("Waveform")
    fig.xlabel("Time (s)")
    fig.ylabel("Amplitude")
    fig.xlim(0.0, 10.0)
    fig.ylim(-1.2, 1.2)
    fig.grid(True)
    fig.legend(True)

    png_bytes = fig.to_png()
    assert _png_dimensions(png_bytes) == (800, 500)

    svg_text = fig.to_svg()
    root = ET.fromstring(svg_text)
    assert root.tag.endswith("svg")
    assert "Waveform" in svg_text
    assert "Time (s)" in svg_text
    assert "Amplitude" in svg_text
    assert "sin(x)" in svg_text

    pdf_bytes = fig.to_pdf()
    reader = PdfReader(io.BytesIO(pdf_bytes))
    assert len(reader.pages) == 1
    pdf_text = reader.pages[0].extract_text() or ""
    assert "Waveform" in pdf_text
    assert "Time (s)" in pdf_text
    assert "sin(x)" in pdf_text

    p_png = tmp_path / "out.png"
    p_svg = tmp_path / "out.svg"
    p_pdf = tmp_path / "out.pdf"
    fig.save(p_png)
    fig.save(p_svg)
    fig.save(p_pdf)
    assert _png_dimensions(p_png.read_bytes()) == (800, 500)
    assert p_svg.read_text(encoding="utf-8") == svg_text
    assert p_pdf.read_bytes().startswith(b"%PDF")


def test_subplots_all_plot_types_numpy_and_lists() -> None:
    fig = Figure(width=1000, height=700, rows=2, cols=2, title="Dashboard")

    # (0, 0): float32 NumPy line + non-contiguous view
    ax0 = fig.axes(0, 0)
    x_f32 = np.linspace(0.0, 5.0, 100, dtype=np.float32)
    ax0.line(x_f32[::2], np.cos(x_f32)[::2], label="cos")
    ax0.title("Line (f32)")
    ax0.legend(True)

    # (0, 1): Python list bar chart
    ax1 = fig.axes(0, 1)
    ax1.bar(["A", "B", "C", "D"], [12, 25, 18, 30], label="counts")
    ax1.title("Bar (lists)")
    ax1.ylabel("Count")

    # (1, 0): int64 NumPy histogram
    ax2 = fig.axes(1, 0)
    vals = np.arange(0, 500, dtype=np.int64) % 37
    ax2.hist(vals, bins=12, color="#16a34a")
    ax2.title("Histogram")
    ax2.xlabel("Bucket")

    # (1, 1): 2D heatmap with plasma colormap
    ax3 = fig.axes(1, 1)
    mat = np.outer(np.linspace(0.0, 1.0, 10), np.linspace(0.0, 1.0, 12))
    ax3.heatmap(mat, cmap="plasma", colorbar=True)
    ax3.title("Heatmap")

    png = fig.to_png()
    assert _png_dimensions(png) == (1000, 700)

    svg = fig.to_svg()
    ET.fromstring(svg)
    for expected in ("Dashboard", "Line (f32)", "Bar (lists)", "Histogram", "Heatmap"):
        assert expected in svg

    pdf = fig.to_pdf()
    text = PdfReader(io.BytesIO(pdf)).pages[0].extract_text() or ""
    for expected in ("Dashboard", "Line (f32)", "Bar (lists)", "Histogram", "Heatmap"):
        assert expected in text


def test_list_fallback_and_colormaps() -> None:
    fig = Figure(width=400, height=300)
    fig.scatter([1, 2, 3, 4], [2.5, 4.0, 1.5, 3.0], color="#ea580c", size=4.0, alpha=0.7)
    assert _png_dimensions(fig.to_png()) == (400, 300)

    for cmap in ("viridis", "plasma", "gray"):
        f_hm = Figure(width=320, height=240)
        f_hm.heatmap([[1.0, 2.0], [3.0, 4.0]], cmap=cmap, colorbar=True)
        assert _png_dimensions(f_hm.to_png()) == (320, 240)


def test_error_cases(tmp_path: Path) -> None:
    fig = Figure()
    with pytest.raises(DataError):
        fig.line([1.0, 2.0], [1.0])

    with pytest.raises(DataError):
        fig.line([], [])

    with pytest.raises(DataError):
        fig.hist(np.array([np.nan, np.inf]), bins=10)

    with pytest.raises(DataError):
        fig.heatmap(np.zeros((2, 3, 4)))

    with pytest.raises(DataError):
        fig.heatmap([[1.0, 2.0], [3.0]])

    with pytest.raises(DataError):
        fig.heatmap([[1.0, 2.0], [3.0, 4.0]], cmap="jet")  # type: ignore[arg-type]

    with pytest.raises(RenderError):
        fig.save(tmp_path / "invalid.bmp")

    multi = Figure(rows=2, cols=2)
    with pytest.raises(PlotError):
        multi.axes(2, 0)
    with pytest.raises(PlotError):
        multi.line([1.0, 2.0], [1.0, 2.0])
