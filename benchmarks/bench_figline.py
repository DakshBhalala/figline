"""End-to-end benchmarks comparing figline against matplotlib (Agg)."""

from __future__ import annotations

import io
import json
import statistics
import subprocess
import sys
import time

import numpy as np


def _peak_rss_mb() -> float:
    if sys.platform == "win32":
        import ctypes
        from ctypes import wintypes

        class PROCESS_MEMORY_COUNTERS(ctypes.Structure):
            _fields_ = [
                ("cb", wintypes.DWORD),
                ("PageFaultCount", wintypes.DWORD),
                ("PeakWorkingSetSize", ctypes.c_size_t),
                ("WorkingSetSize", ctypes.c_size_t),
                ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                ("PagefileUsage", ctypes.c_size_t),
                ("PeakPagefileUsage", ctypes.c_size_t),
            ]

        counters = PROCESS_MEMORY_COUNTERS()
        counters.cb = ctypes.sizeof(PROCESS_MEMORY_COUNTERS)
        k32 = ctypes.windll.kernel32
        k32.GetCurrentProcess.restype = wintypes.HANDLE
        k32.K32GetProcessMemoryInfo.argtypes = [
            wintypes.HANDLE,
            ctypes.POINTER(PROCESS_MEMORY_COUNTERS),
            wintypes.DWORD,
        ]
        k32.K32GetProcessMemoryInfo.restype = wintypes.BOOL
        proc = k32.GetCurrentProcess()
        if k32.K32GetProcessMemoryInfo(proc, ctypes.byref(counters), counters.cb):
            return counters.PeakWorkingSetSize / (1024 * 1024)
        return 0.0

    import resource

    rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    divisor = 1024 * 1024 if sys.platform == "darwin" else 1024
    return rss / divisor


def _bench_figline() -> dict[str, float]:
    import figline

    rng = np.random.default_rng(42)
    x_line = np.linspace(0.0, 100.0, 200_000, dtype=np.float64)
    y_line = np.sin(x_line) + 0.1 * rng.standard_normal(200_000)

    x_scat = rng.standard_normal(100_000)
    y_scat = rng.standard_normal(100_000)

    batch_x = np.linspace(0.0, 10.0, 250, dtype=np.float64)
    batch_y1 = np.sin(batch_x)
    batch_y2 = np.cos(batch_x)
    batch_hist = rng.standard_normal(2000)

    def line_png() -> bytes:
        fig = figline.Figure(width=900, height=500)
        fig.line(x_line, y_line, label="signal")
        fig.title("200k Time Series")
        fig.xlabel("Time")
        fig.ylabel("Value")
        return fig.to_png()

    def line_pdf() -> bytes:
        fig = figline.Figure(width=900, height=500)
        fig.line(x_line, y_line, label="signal")
        fig.title("200k Time Series")
        fig.xlabel("Time")
        fig.ylabel("Value")
        return fig.to_pdf()

    def scatter_png() -> bytes:
        fig = figline.Figure(width=800, height=500)
        fig.scatter(x_scat, y_scat, size=2.0, alpha=0.5)
        fig.title("100k Scatter")
        return fig.to_png()

    def batch_one(i: int) -> bytes:
        fig = figline.Figure(width=900, height=420, rows=1, cols=2, title=f"Chart {i}")
        ax0 = fig.axes(0, 0)
        ax0.line(batch_x, batch_y1, label="sin")
        ax0.line(batch_x, batch_y2, label="cos")
        ax0.legend(True)
        ax1 = fig.axes(0, 1)
        ax1.hist(batch_hist, bins=20)
        return fig.to_png()

    assert line_png()[:8] == b"\x89PNG\r\n\x1a\n"
    assert line_pdf().startswith(b"%PDF")
    assert scatter_png()[:8] == b"\x89PNG\r\n\x1a\n"
    assert batch_one(0)[:8] == b"\x89PNG\r\n\x1a\n"

    t_line_png = []
    t_line_pdf = []
    t_scatter = []
    for _ in range(3):
        t0 = time.perf_counter()
        line_png()
        t_line_png.append(time.perf_counter() - t0)

        t0 = time.perf_counter()
        line_pdf()
        t_line_pdf.append(time.perf_counter() - t0)

        t0 = time.perf_counter()
        scatter_png()
        t_scatter.append(time.perf_counter() - t0)

    t_batch = []
    for _ in range(3):
        t0 = time.perf_counter()
        for i in range(100):
            batch_one(i)
        t_batch.append(time.perf_counter() - t0)

    return {
        "line_200k_png_s": statistics.median(t_line_png),
        "line_200k_pdf_s": statistics.median(t_line_pdf),
        "scatter_100k_png_s": statistics.median(t_scatter),
        "batch_100_png_s": statistics.median(t_batch),
        "peak_rss_mb": _peak_rss_mb(),
    }


def _bench_matplotlib() -> dict[str, float]:
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    rng = np.random.default_rng(42)
    x_line = np.linspace(0.0, 100.0, 200_000, dtype=np.float64)
    y_line = np.sin(x_line) + 0.1 * rng.standard_normal(200_000)

    x_scat = rng.standard_normal(100_000)
    y_scat = rng.standard_normal(100_000)

    batch_x = np.linspace(0.0, 10.0, 250, dtype=np.float64)
    batch_y1 = np.sin(batch_x)
    batch_y2 = np.cos(batch_x)
    batch_hist = rng.standard_normal(2000)

    def line_export(fmt: str) -> bytes:
        fig, ax = plt.subplots(figsize=(9, 5), dpi=100)
        ax.plot(x_line, y_line, label="signal")
        ax.set_title("200k Time Series")
        ax.set_xlabel("Time")
        ax.set_ylabel("Value")
        buf = io.BytesIO()
        fig.savefig(buf, format=fmt)
        plt.close(fig)
        return buf.getvalue()

    def scatter_png() -> bytes:
        fig, ax = plt.subplots(figsize=(8, 5), dpi=100)
        ax.scatter(x_scat, y_scat, s=4.0, alpha=0.5)
        ax.set_title("100k Scatter")
        buf = io.BytesIO()
        fig.savefig(buf, format="png")
        plt.close(fig)
        return buf.getvalue()

    def batch_one(i: int) -> bytes:
        fig, (ax0, ax1) = plt.subplots(1, 2, figsize=(9, 4.2), dpi=100)
        fig.suptitle(f"Chart {i}")
        ax0.plot(batch_x, batch_y1, label="sin")
        ax0.plot(batch_x, batch_y2, label="cos")
        ax0.legend()
        ax1.hist(batch_hist, bins=20)
        buf = io.BytesIO()
        fig.savefig(buf, format="png")
        plt.close(fig)
        return buf.getvalue()

    assert line_export("png")[:8] == b"\x89PNG\r\n\x1a\n"
    assert line_export("pdf").startswith(b"%PDF")
    assert scatter_png()[:8] == b"\x89PNG\r\n\x1a\n"
    assert batch_one(0)[:8] == b"\x89PNG\r\n\x1a\n"

    t_line_png = []
    t_line_pdf = []
    t_scatter = []
    for _ in range(3):
        t0 = time.perf_counter()
        line_export("png")
        t_line_png.append(time.perf_counter() - t0)

        t0 = time.perf_counter()
        line_export("pdf")
        t_line_pdf.append(time.perf_counter() - t0)

        t0 = time.perf_counter()
        scatter_png()
        t_scatter.append(time.perf_counter() - t0)

    t_batch = []
    for _ in range(3):
        t0 = time.perf_counter()
        for i in range(100):
            batch_one(i)
        t_batch.append(time.perf_counter() - t0)

    return {
        "line_200k_png_s": statistics.median(t_line_png),
        "line_200k_pdf_s": statistics.median(t_line_pdf),
        "scatter_100k_png_s": statistics.median(t_scatter),
        "batch_100_png_s": statistics.median(t_batch),
        "peak_rss_mb": _peak_rss_mb(),
    }


def main() -> None:
    if len(sys.argv) == 3 and sys.argv[1] == "--worker":
        fn = _bench_figline if sys.argv[2] == "figline" else _bench_matplotlib
        print(json.dumps(fn()))
        return

    targets = ["figline"]
    try:
        __import__("matplotlib")
        targets.append("matplotlib")
    except ImportError:
        print("skipping matplotlib: not installed", flush=True)

    print(
        f"{'library':<12} {'200k line PNG':>14} {'200k line PDF':>14} "
        f"{'100k scatter':>13} {'100x batch PNG':>15} {'peak RSS (MB)':>14}",
        flush=True,
    )
    for lib in targets:
        proc = subprocess.run(
            [sys.executable, __file__, "--worker", lib],
            capture_output=True,
            text=True,
            check=False,
            timeout=180,
        )
        if proc.returncode != 0:
            err = proc.stderr.strip() or proc.stdout.strip()
            print(f"{lib:<12} ERROR: {err}", flush=True)
            continue
        res = json.loads(proc.stdout.strip())
        print(
            f"{lib:<12} {res['line_200k_png_s']:>14.4f} {res['line_200k_pdf_s']:>14.4f} "
            f"{res['scatter_100k_png_s']:>13.4f} {res['batch_100_png_s']:>15.4f} "
            f"{res['peak_rss_mb']:>14.2f}",
            flush=True,
        )


if __name__ == "__main__":
    main()
